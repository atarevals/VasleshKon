//! Writes `vk_core::hosts` results to a hosts file. The caller names the file.

use std::fs::{self, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::mem::{size_of, zeroed};
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::thread;
use std::time::Duration;

use vk_core::hosts::{self, Applied, Cleaned, NotText};
use vk_core::services::Service;
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION, ERROR_SUCCESS,
    ERROR_UNABLE_TO_REMOVE_REPLACED, ERROR_VIRUS_INFECTED, HANDLE, LocalFree,
};
use windows_sys::Win32::Security::Authorization::{
    GetNamedSecurityInfoW, SE_FILE_OBJECT, SetNamedSecurityInfoW,
};
use windows_sys::Win32::Security::{
    AdjustTokenPrivileges, EqualSid, GROUP_SECURITY_INFORMATION, LookupPrivilegeValueW,
    OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, SE_PRIVILEGE_ENABLED, SE_RESTORE_NAME,
    TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES,
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_READONLY, GetFileAttributesW, INVALID_FILE_ATTRIBUTES,
    ReplaceFileW, SetFileAttributesW,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

const TRIES: u32 = 3;
/// The original waits this long when another program holds the file.
const BUSY_WAIT: Duration = Duration::from_millis(400);

#[derive(Debug)]
pub enum HostsError {
    /// Security software or another program does not let the file be written.
    Blocked(io::Error),
    /// The file is not text, see `vk_core::hosts::NotText`.
    NotText,
    /// Someone else changed the file during every try.
    Changed,
    /// The file reads back different from what was written.
    Verify,
    Io(io::Error),
}

impl From<io::Error> for HostsError {
    fn from(error: io::Error) -> Self {
        let code = error.raw_os_error().map(|code| code as u32);
        let blocked = [
            ERROR_ACCESS_DENIED,
            ERROR_SHARING_VIOLATION,
            ERROR_VIRUS_INFECTED,
            ERROR_UNABLE_TO_REMOVE_REPLACED,
        ];
        if error.kind() == ErrorKind::PermissionDenied
            || code.is_some_and(|code| blocked.contains(&code))
        {
            Self::Blocked(error)
        } else {
            Self::Io(error)
        }
    }
}

/// Puts our block into the file, see `vk_core::hosts::apply`.
pub fn apply(path: &Path, services: &[Service], installed: &str) -> Result<Applied, HostsError> {
    update(path, |hosts| {
        let applied = hosts::apply(hosts, services, installed)?;
        Ok((applied.bytes.clone(), applied))
    })
}

/// Takes out what is ours, see `vk_core::hosts::remove`.
pub fn remove(path: &Path) -> Result<Cleaned, HostsError> {
    update(path, |hosts| {
        let cleaned = hosts::remove(hosts);
        Ok((cleaned.bytes.clone(), cleaned))
    })
}

/// Replaces the file with what `change` makes of its bytes, unless that is the same. The first
/// time, the earlier file is kept beside it as `.VasleshKon.bak`. The replacement is atomic and
/// keeps the owner, the group, the access list and the attributes.
pub fn update<T>(
    path: &Path,
    mut change: impl FnMut(&[u8]) -> Result<(Vec<u8>, T), NotText>,
) -> Result<T, HostsError> {
    let mut tries = 1;
    loop {
        let old = read(path)?;
        let before = old.as_deref().unwrap_or_default();
        let (new, report) = change(before).map_err(|NotText| HostsError::NotText)?;
        if new == before {
            return Ok(report);
        }
        if let Some(old) = &old {
            keep_first(&suffixed(path, ".VasleshKon.bak"), old);
        }
        match write(path, old.as_deref(), &new) {
            Ok(true) => {
                return match read(path)? {
                    Some(written) if written == new => Ok(report),
                    _ => Err(HostsError::Verify),
                };
            }
            // The file is no longer what `change` saw.
            Ok(false) if tries == TRIES => return Err(HostsError::Changed),
            Ok(false) => {}
            Err(error) if tries < TRIES && is_busy(&error) => thread::sleep(BUSY_WAIT),
            Err(error) => return Err(error.into()),
        }
        tries += 1;
    }
}

fn read(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn is_busy(error: &io::Error) -> bool {
    error.raw_os_error() == Some(ERROR_SHARING_VIOLATION as i32)
}

fn suffixed(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

/// As in the original, a backup that cannot be made does not stop the write.
fn keep_first(backup: &Path, bytes: &[u8]) {
    let created = OpenOptions::new().write(true).create_new(true).open(backup);
    if let Ok(mut file) = created {
        let _ = file.write_all(bytes).and_then(|()| file.sync_all());
    }
}

/// Writes `new` beside the file and moves it into place. `false`, with nothing changed, if the
/// file no longer holds `old`.
fn write(path: &Path, old: Option<&[u8]>, new: &[u8]) -> io::Result<bool> {
    let temporary = suffixed(path, &format!(".VasleshKon.{}.tmp", std::process::id()));
    let result = write_through(path, &temporary, old, new);
    if !matches!(result, Ok(true)) {
        // Our own file, which did not get its new name.
        let _ = fs::remove_file(&temporary);
    }
    result
}

fn write_through(
    path: &Path,
    temporary: &Path,
    old: Option<&[u8]>,
    new: &[u8],
) -> io::Result<bool> {
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(temporary)?;
    file.write_all(new)?;
    file.sync_all()?;
    drop(file);

    // shortcut: a write by someone else between this read and the move is lost. Windows has no
    // compare-and-replace; a lock would only stop programs that also take it.
    if read(path)?.as_deref() != old {
        return Ok(false);
    }
    if old.is_none() {
        fs::rename(temporary, path)?;
        return Ok(true);
    }
    keep_owner(path, temporary)?;
    let attributes = attributes(path)?;
    let read_only = attributes & FILE_ATTRIBUTE_READONLY != 0;
    if read_only {
        set_attributes(path, attributes & !FILE_ATTRIBUTE_READONLY)?;
    }
    let replaced = replace(path, temporary);
    // Also puts back the flag when the replacement failed.
    let restored = set_attributes(path, attributes);
    replaced?;
    restored?;
    Ok(true)
}

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

fn attributes(path: &Path) -> io::Result<u32> {
    // SAFETY: the path is null-terminated.
    let attributes = unsafe { GetFileAttributesW(wide(path).as_ptr()) };
    if attributes == INVALID_FILE_ATTRIBUTES {
        return Err(io::Error::last_os_error());
    }
    Ok(attributes)
}

fn set_attributes(path: &Path, attributes: u32) -> io::Result<()> {
    let attributes = match attributes {
        0 => FILE_ATTRIBUTE_NORMAL,
        other => other,
    };
    // SAFETY: the path is null-terminated.
    if unsafe { SetFileAttributesW(wide(path).as_ptr(), attributes) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// `ReplaceFileW` keeps the access list and streams of the file it replaces.
fn replace(path: &Path, replacement: &Path) -> io::Result<()> {
    // SAFETY: both paths are null-terminated, and the other arguments are not used.
    let done = unsafe {
        ReplaceFileW(
            wide(path).as_ptr(),
            wide(replacement).as_ptr(),
            null(),
            0,
            null(),
            null(),
        )
    };
    if done == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// The owner and primary group of a file, inside the descriptor that holds them.
struct Owner {
    user: PSID,
    group: PSID,
    descriptor: PSECURITY_DESCRIPTOR,
}

const OWNER_AND_GROUP: u32 = OWNER_SECURITY_INFORMATION | GROUP_SECURITY_INFORMATION;

impl Owner {
    fn of(path: &Path) -> io::Result<Self> {
        let (mut user, mut group, mut descriptor) = (null_mut(), null_mut(), null_mut());
        // SAFETY: the path is null-terminated and the out pointers are valid.
        let status = unsafe {
            GetNamedSecurityInfoW(
                wide(path).as_ptr(),
                SE_FILE_OBJECT,
                OWNER_AND_GROUP,
                &mut user,
                &mut group,
                null_mut(),
                null_mut(),
                &mut descriptor,
            )
        };
        if status != ERROR_SUCCESS {
            return Err(io::Error::from_raw_os_error(status as i32));
        }
        Ok(Self {
            user,
            group,
            descriptor,
        })
    }

    fn same(&self, other: &Self) -> bool {
        // SAFETY: all four point into live descriptors.
        unsafe { EqualSid(self.user, other.user) != 0 && EqualSid(self.group, other.group) != 0 }
    }
}

impl Drop for Owner {
    fn drop(&mut self) {
        // SAFETY: the descriptor came from GetNamedSecurityInfoW.
        unsafe { LocalFree(self.descriptor) };
    }
}

/// Gives the replacement the owner and group of the file. `ReplaceFileW` carries neither over.
fn keep_owner(path: &Path, replacement: &Path) -> io::Result<()> {
    let wanted = Owner::of(path)?;
    if wanted.same(&Owner::of(replacement)?) {
        return Ok(());
    }
    // Naming another account as owner needs this right, which elevated processes hold.
    allow_restore();
    // SAFETY: the path is null-terminated and both SIDs live as long as `wanted`.
    let status = unsafe {
        SetNamedSecurityInfoW(
            wide(replacement).as_ptr(),
            SE_FILE_OBJECT,
            OWNER_AND_GROUP,
            wanted.user,
            wanted.group,
            null(),
            null(),
        )
    };
    if status != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(status as i32));
    }
    Ok(())
}

/// Turns on the restore privilege if the process has it. Without it, setting the owner fails
/// and says so.
fn allow_restore() {
    // SAFETY: every structure is plain data, and each pointer is valid for its call.
    unsafe {
        let mut token: HANDLE = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES, &mut token) == 0 {
            return;
        }
        let mut privileges: TOKEN_PRIVILEGES = zeroed();
        privileges.PrivilegeCount = 1;
        privileges.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
        let found =
            LookupPrivilegeValueW(null(), SE_RESTORE_NAME, &mut privileges.Privileges[0].Luid);
        if found != 0 {
            AdjustTokenPrivileges(
                token,
                0,
                &privileges,
                size_of::<TOKEN_PRIVILEGES>() as u32,
                null_mut(),
                null_mut(),
            );
        }
        CloseHandle(token);
    }
}
