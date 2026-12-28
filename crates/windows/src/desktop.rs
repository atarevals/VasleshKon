//! The user in front of the screen, who may be someone else than the account that approved the
//! elevation. Their folders are only changed with their own rights: an elevated process could be
//! led somewhere else by a link.

use std::ffi::{OsStr, c_void};
use std::io::{self, ErrorKind};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::process::ExitCode;
use std::ptr::{null, null_mut};
use std::time::Duration;

use vk_core::ports::Observer;
use vk_core::preflight::Line;
use windows_sys::Win32::Foundation::WAIT_OBJECT_0;
use windows_sys::Win32::Security::{
    DuplicateTokenEx, SecurityImpersonation, TOKEN_ADJUST_DEFAULT, TOKEN_ADJUST_SESSIONID,
    TOKEN_ASSIGN_PRIMARY, TOKEN_DUPLICATE, TOKEN_QUERY, TokenPrimary, TokenSessionId,
};
use windows_sys::Win32::System::Environment::{CreateEnvironmentBlock, DestroyEnvironmentBlock};
use windows_sys::Win32::System::Threading::{
    CREATE_NO_WINDOW, CREATE_UNICODE_ENVIRONMENT, CreateProcessWithTokenW, GetCurrentProcess,
    GetExitCodeProcess, OpenProcess, OpenProcessToken, PROCESS_INFORMATION,
    PROCESS_QUERY_LIMITED_INFORMATION, STARTUPINFOW, TerminateProcess, WaitForSingleObject,
};

use crate::observe::WindowsObserver;
use crate::profiles::{Profile, ProfileError, Restart};
use crate::setup::{token_information, user_of};

/// The first argument of the child process.
pub const PROFILES: &str = "--profiles";
const CHILD_WAIT: Duration = Duration::from_secs(60);
/// The child has no console, so these exit codes stand for a line to print.
const REOPENED: u8 = 10;
const NO_SHORTCUT: u8 = 11;
const NO_DISCORD: u8 = 12;
const NOT_FOUND: &str = "Discord was not found on this PC. Download the installer from \
    discord.com/download and run it once.";

/// What happens to the settings of the user's Discord.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profiles {
    BridgeOn,
    BridgeOff,
    Clear,
    /// `BridgeOn`, but says so if there is no Discord. Only while the bridge listens.
    Repair,
    /// Closes Discord if it runs, and opens it.
    Restart,
}

impl Profiles {
    const ALL: [Self; 5] = [
        Self::BridgeOn,
        Self::BridgeOff,
        Self::Clear,
        Self::Repair,
        Self::Restart,
    ];

    const fn name(self) -> &'static str {
        match self {
            Self::BridgeOn => "bridge-on",
            Self::BridgeOff => "bridge-off",
            Self::Clear => "clear",
            Self::Repair => "repair",
            Self::Restart => "restart",
        }
    }
}

/// Changes the profiles of the user this process runs as. It refuses to work with raised rights.
/// Returns a line to print, if any.
pub fn change_own_profiles(what: Profiles) -> io::Result<Option<Line>> {
    let refused = |e: ProfileError| io::Error::other(e.to_string());
    let profile = Profile::current().map_err(refused)?;
    let reports = match what {
        Profiles::BridgeOn => profile.apply(true),
        Profiles::BridgeOff => profile.apply(false),
        Profiles::Clear => profile.clear(),
        Profiles::Repair if !profile.installed() => {
            return Ok(Some(Line::Info(NOT_FOUND.into())));
        }
        Profiles::Repair => profile.apply(true),
        Profiles::Restart => {
            let restart = profile.restart_discord();
            let text = restart.message().unwrap_or_default();
            return match restart {
                Restart::Reopened => Ok(Some(Line::Ok(text))),
                Restart::NoShortcut => Ok(Some(Line::Info(text))),
                Restart::Failed(_) => Err(io::Error::other(text)),
            };
        }
    };
    for report in reports {
        report.result.map_err(refused)?;
    }
    Ok(None)
}

/// The child's side.
pub fn change_profiles(name: &str) -> ExitCode {
    let Some(what) = Profiles::ALL.into_iter().find(|what| what.name() == name) else {
        return ExitCode::from(2);
    };
    match change_own_profiles(what) {
        Ok(None) => ExitCode::SUCCESS,
        Ok(Some(_)) if what == Profiles::Repair => ExitCode::from(NO_DISCORD),
        Ok(Some(Line::Ok(_))) => ExitCode::from(REOPENED),
        Ok(Some(_)) => ExitCode::from(NO_SHORTCUT),
        Err(_) => ExitCode::FAILURE,
    }
}

/// The elevated side: has `cli`, which is `vasleshkon-cli.exe`, change the profiles with the rights
/// of the desktop user. Returns a line to print, if any. An error is worth a warning only.
pub fn change_profiles_as_user(cli: &Path, what: Profiles) -> io::Result<Option<String>> {
    let shell = shell()?.ok_or_else(|| io::Error::other("Nobody is signed in to the desktop."))?;
    line_of(what, run_as(&shell, cli, &[PROFILES, what.name()])?)
}

fn line_of(what: Profiles, code: u32) -> io::Result<Option<String>> {
    let restarted = what == Profiles::Restart;
    match u8::try_from(code) {
        Ok(0) => Ok(None),
        Ok(REOPENED) if restarted => Ok(Restart::Reopened.message()),
        Ok(NO_SHORTCUT) if restarted => Ok(Restart::NoShortcut.message()),
        Ok(NO_DISCORD) if what == Profiles::Repair => Ok(Some(NOT_FOUND.into())),
        _ if restarted => Err(io::Error::other("Could not restart Discord.")),
        _ => Err(io::Error::other(
            "The settings of Discord could not be changed.",
        )),
    }
}

/// The user whose desktop this is, or of this process if there is none.
pub fn desktop_user() -> io::Result<String> {
    match shell()? {
        Some(shell) => user_of(shell.as_raw_handle()),
        // SAFETY: the pseudo handle is always valid.
        None => user_of(unsafe { GetCurrentProcess() }),
    }
}

/// The desktop's own process in this session.
fn shell() -> io::Result<Option<OwnedHandle>> {
    // A successful query for this class writes one 32-bit number.
    let session = |process| {
        let buffer = token_information(process, TokenSessionId, size_of::<u32>());
        buffer.map(|buffer| buffer[0] as u32)
    };
    // SAFETY: the pseudo handle is always valid.
    let own_session = session(unsafe { GetCurrentProcess() })?;
    let observer = WindowsObserver::from_env().map_err(io::Error::other)?;
    let processes = observer.observe().processes.unwrap_or_default();
    let is_shell = |name: &str| name.eq_ignore_ascii_case("explorer");
    Ok(processes
        .iter()
        .filter(|process| is_shell(&process.name))
        .find_map(|process| {
            // SAFETY: no pointers are passed.
            let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process.pid) };
            if handle.is_null() {
                return None;
            }
            // SAFETY: the handle is valid and has no other owner.
            let handle = unsafe { OwnedHandle::from_raw_handle(handle) };
            let same = session(handle.as_raw_handle()).is_ok_and(|s| s == own_session);
            (same && user_of(handle.as_raw_handle()).is_ok()).then_some(handle)
        }))
}

/// The environment of a user, freed when dropped.
struct Environment(*mut c_void);

impl Drop for Environment {
    fn drop(&mut self) {
        // SAFETY: this value owns the block.
        unsafe { DestroyEnvironmentBlock(self.0) };
    }
}

/// A copy of the token `process` runs with, for starting another one.
fn copy_token(process: &OwnedHandle) -> io::Result<OwnedHandle> {
    let mut token = null_mut();
    // SAFETY: the process handle is open and `token` is a valid place.
    let opened = unsafe {
        OpenProcessToken(
            process.as_raw_handle(),
            TOKEN_DUPLICATE | TOKEN_QUERY,
            &mut token,
        )
    };
    if opened == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the token is valid and has no other owner.
    let token = unsafe { OwnedHandle::from_raw_handle(token) };
    // What `CreateProcessWithTokenW` asks for.
    let access = TOKEN_QUERY
        | TOKEN_DUPLICATE
        | TOKEN_ASSIGN_PRIMARY
        | TOKEN_ADJUST_DEFAULT
        | TOKEN_ADJUST_SESSIONID;
    let mut copy = null_mut();
    // SAFETY: the token is open, no attributes are passed and `copy` is a valid place.
    let copied = unsafe {
        DuplicateTokenEx(
            token.as_raw_handle(),
            access,
            null(),
            SecurityImpersonation,
            TokenPrimary,
            &mut copy,
        )
    };
    if copied == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the copy is valid and has no other owner.
    Ok(unsafe { OwnedHandle::from_raw_handle(copy) })
}

/// Runs `program` without a window and with the rights and the environment of the user `process`
/// belongs to, and returns its exit code. `args` must be plain words.
fn run_as(process: &OwnedHandle, program: &Path, args: &[&str]) -> io::Result<u32> {
    let token = copy_token(process)?;
    let mut environment = null_mut();
    // SAFETY: the output is a valid place and the token is open.
    if unsafe { CreateEnvironmentBlock(&mut environment, token.as_raw_handle(), 0) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let environment = Environment(environment);

    let wide = |text: &OsStr| text.encode_wide().chain([0]).collect::<Vec<u16>>();
    // A path cannot contain a quotation mark.
    let mut line = wide(format!("\"{}\" {}", program.display(), args.join(" ")).as_ref());
    let folder = wide(program.parent().ok_or(ErrorKind::InvalidInput)?.as_ref());
    let program = wide(program.as_ref());
    // SAFETY: both are plain data, for which zeros are valid.
    let (mut startup, mut started): (STARTUPINFOW, PROCESS_INFORMATION) =
        unsafe { (std::mem::zeroed(), std::mem::zeroed()) };
    startup.cb = size_of::<STARTUPINFOW>() as u32;
    // SAFETY: the token is open, all texts are null-terminated, the line is writable, and
    // everything lives through the call.
    let ok = unsafe {
        CreateProcessWithTokenW(
            token.as_raw_handle(),
            0,
            program.as_ptr(),
            line.as_mut_ptr(),
            CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT,
            environment.0,
            folder.as_ptr(),
            &startup,
            &mut started,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: both handles are valid and have no other owner.
    let (child, _thread) = unsafe {
        (
            OwnedHandle::from_raw_handle(started.hProcess),
            OwnedHandle::from_raw_handle(started.hThread),
        )
    };
    let mut code = 0;
    // SAFETY: the handle is open and `code` is a valid place.
    unsafe {
        let wait = CHILD_WAIT.as_millis() as u32;
        if WaitForSingleObject(child.as_raw_handle(), wait) != WAIT_OBJECT_0 {
            TerminateProcess(child.as_raw_handle(), 1);
            return Err(ErrorKind::TimedOut.into());
        }
        if GetExitCodeProcess(child.as_raw_handle(), &mut code) == 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unknown_word_changes_nothing() {
        for word in ["", "on", "bridge", "CLEAR"] {
            assert_eq!(change_profiles(word), ExitCode::from(2), "{word}");
        }
    }

    #[test]
    fn only_a_restart_or_a_missing_discord_has_something_to_print() {
        let line = |what, code| line_of(what, code).map_err(drop);
        let reopened = Ok(Some("Reopening Discord.".to_owned()));
        assert_eq!(line(Profiles::Restart, REOPENED.into()), reopened);
        assert!(
            line(Profiles::Restart, NO_SHORTCUT.into())
                .unwrap()
                .is_some()
        );
        for what in Profiles::ALL {
            assert_eq!(line(what, 0), Ok(None));
            // 266 is `REOPENED` in the lowest byte only.
            for code in [1, 266, 0xC000_0005] {
                assert_eq!(line(what, code), Err(()), "{what:?} {code}");
            }
        }
        assert_eq!(line(Profiles::Clear, REOPENED.into()), Err(()));
        let missing = line(Profiles::Repair, NO_DISCORD.into()).unwrap().unwrap();
        assert!(
            missing.contains("discord.com/download and run it"),
            "{missing}"
        );
        assert_eq!(line(Profiles::BridgeOn, NO_DISCORD.into()), Err(()));
    }

    /// Reads only: the token and the environment of whoever is signed in.
    #[test]
    fn the_desktop_belongs_to_the_user_of_this_test() {
        // SAFETY: the pseudo handle is always valid.
        let own = user_of(unsafe { GetCurrentProcess() }).unwrap();
        assert_eq!(desktop_user().unwrap(), own);
        if let Some(shell) = shell().unwrap() {
            copy_token(&shell).unwrap();
        }
    }

    /// Starting a process with another token needs an administrator. Without one, the setup gets
    /// an error it can turn into a warning.
    #[test]
    fn without_the_right_nothing_is_started() {
        if crate::setup::is_elevated().unwrap() {
            return;
        }
        let Some(shell) = shell().unwrap() else {
            return;
        };
        let program = std::env::current_exe().unwrap();
        assert!(run_as(&shell, &program, &["--list"]).is_err());
    }
}
