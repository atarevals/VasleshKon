//! Saves what `vk_core::profiles` decides into the current user's Discord folders, and restarts
//! a Discord that was running. Only the unelevated program of that same user does this.

use std::ffi::c_void;
use std::fs;
use std::io::{self, Write as _};
use std::mem::{size_of, zeroed};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr::{null, null_mut};
use std::thread::sleep;
use std::time::Duration;

use serde_json::{Value, json};
use vk_core::preflight::Target;
use vk_core::profiles::{
    Change, Created, Edit, Record, Refused, Write, add_launcher_endpoint, launcher_toml,
    restore_settings_json, settings_json,
};
use windows_sys::Win32::Foundation::{
    ERROR_ALREADY_EXISTS, ERROR_SHARING_VIOLATION, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Security::{
    GetTokenInformation, TOKEN_QUERY, TokenElevationType, TokenElevationTypeFull,
};
use windows_sys::Win32::Storage::FileSystem::{MoveFileExW, ReplaceFileW};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};

use crate::control::{self, ControlError};

/// How often to start over when the file changes under us.
const ATTEMPTS: u32 = 5;
/// A record holds at most two copies of a file the rules accept, spelled out as numbers.
const MAX_RECORD_BYTES: u64 = 16 * 1024 * 1024;
const OUR_KEYS: [&str; 4] = [
    "NEW_UPDATE_ENDPOINT",
    "DESKTOP_TTI_UPDATE_CHECK_DEADLINE_MS",
    "VasleshKon_MANAGED_UPDATE",
    "new_update_endpoint",
];

/// Roaming folder, install folder, program and Start menu shortcut of each Discord.
const CHANNELS: [[&str; 4]; 3] = [
    ["discord", "Discord", "Discord.exe", "Discord.lnk"],
    [
        "discordptb",
        "DiscordPTB",
        "DiscordPTB.exe",
        "Discord PTB.lnk",
    ],
    [
        "discordcanary",
        "DiscordCanary",
        "DiscordCanary.exe",
        "Discord Canary.lnk",
    ],
];

#[derive(Debug)]
pub enum ProfileError {
    /// The rules left the file alone.
    Refused(&'static str),
    /// Another program holds the file open.
    Locked,
    /// Something kept rewriting the file while we tried.
    Changing,
    /// This process was elevated, so it may be acting for another account.
    Elevated,
    Io(io::Error),
}

impl std::fmt::Display for ProfileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Refused(why) => write!(f, "Left unchanged: {why}."),
            Self::Locked => write!(f, "Another program has the file open."),
            Self::Changing => write!(f, "The file kept changing. Close Discord and try again."),
            Self::Elevated => write!(f, "Run this without administrator rights."),
            Self::Io(error) => write!(f, "{}", crate::reason(error)),
        }
    }
}

impl std::error::Error for ProfileError {}

impl From<io::Error> for ProfileError {
    fn from(error: io::Error) -> Self {
        match error.raw_os_error() {
            Some(code) if code == ERROR_SHARING_VIOLATION as i32 => Self::Locked,
            _ => Self::Io(error),
        }
    }
}

impl From<Refused> for ProfileError {
    fn from(refused: Refused) -> Self {
        Self::Refused(refused.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Unchanged,
    Written,
    Removed,
}

/// What happened to one file.
#[derive(Debug)]
pub struct Report {
    pub path: PathBuf,
    pub result: Result<Outcome, ProfileError>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Restart {
    Reopened,
    /// It was closed, and there is no shortcut to open it with.
    NoShortcut,
    Failed(String),
}

impl Restart {
    /// The line to print, as the original worded it.
    pub fn message(&self) -> Option<String> {
        match self {
            Self::Reopened => Some("Reopening Discord.".into()),
            Self::NoShortcut => Some(
                "Discord app not found. Open it manually if installed, or use the browser version."
                    .into(),
            ),
            Self::Failed(why) => Some(format!("Could not restart Discord: {why}")),
        }
    }
}

#[derive(Clone, Copy)]
enum Kind {
    Settings,
    Launcher,
}

struct ProfileFile {
    kind: Kind,
    path: PathBuf,
    /// Where we remember what we changed in it.
    record: PathBuf,
}

/// The folders of one user.
pub struct Profile {
    roaming: PathBuf,
    local: PathBuf,
    records: PathBuf,
}

impl Profile {
    /// For tests, and for the elevated command line once it runs this step with the desktop
    /// user's own token. An elevated process must never write into a user's folder: the user
    /// could swap a link in. Every write refuses one.
    pub fn new(roaming: PathBuf, local: PathBuf, records: PathBuf) -> Self {
        Self {
            roaming,
            local,
            records,
        }
    }

    /// The signed-in user's own folders, records included.
    pub fn current() -> Result<Self, ProfileError> {
        if elevated_by_uac()? {
            return Err(ProfileError::Elevated);
        }
        let folder = |name| {
            std::env::var_os(name)
                .map(PathBuf::from)
                .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
        };
        let local = folder("LOCALAPPDATA")?;
        let records = local.join(r"VasleshKon\discord");
        Ok(Self::new(folder("APPDATA")?, local, records))
    }

    /// Whether any Discord is installed, so a repair has something to work on.
    pub fn installed(&self) -> bool {
        CHANNELS
            .iter()
            .any(|[_, folder, ..]| self.local.join(folder).is_dir())
    }

    /// Points every installed Discord at the bridge, or back away from it. Safe to repeat,
    /// which is how one installed later is picked up.
    pub fn apply(&self, bridge: bool) -> Vec<Report> {
        self.each(|kind, content, record| match kind {
            Kind::Settings => settings_json(content, bridge, record),
            Kind::Launcher => launcher_toml(content, bridge, record),
        })
    }

    /// Takes back everything of ours.
    pub fn clear(&self) -> Vec<Report> {
        let reports = self.each(|kind, content, record| match kind {
            Kind::Settings => restore_settings_json(content, record),
            Kind::Launcher => launcher_toml(content, false, record),
        });
        // Like every other write here, never while elevated.
        if matches!(elevated_by_uac(), Ok(false)) {
            self.tidy();
        }
        reports
    }

    /// Uninstall leaves nothing of ours: the records of a Discord that is gone have nothing
    /// left to restore, and then the empty folders go.
    fn tidy(&self) {
        for [roaming, local, ..] in CHANNELS {
            for (folder, record) in [
                (
                    self.roaming.join(roaming),
                    format!("{roaming}-settings.json"),
                ),
                (self.local.join(local), format!("{local}-launcher.json")),
            ] {
                if !folder.is_dir() {
                    let _ = fs::remove_file(self.records.join(record));
                }
            }
        }
        // `remove_dir` refuses a folder that still holds anything.
        let _ = fs::remove_dir(&self.records);
        let product = self.records.parent();
        if let Some(product) = product.filter(|p| p.file_name().is_some_and(|n| n == "VasleshKon"))
        {
            let _ = fs::remove_dir(product);
        }
    }

    /// The tray's check: adds the launcher line where Discord has none. The caller has
    /// confirmed that the bridge is listening.
    pub fn repair(&self) -> Vec<Report> {
        self.files()
            .into_iter()
            .filter(|file| matches!(file.kind, Kind::Launcher))
            .map(|file| Report {
                result: rewrite(&file.path, &file.record, add_launcher_endpoint),
                path: file.path,
            })
            .collect()
    }

    fn each(
        &self,
        rule: impl Fn(Kind, Option<&[u8]>, &Record) -> Result<Edit, Refused>,
    ) -> Vec<Report> {
        self.files()
            .into_iter()
            .map(|file| Report {
                result: rewrite(&file.path, &file.record, |content, record| {
                    rule(file.kind, content, record)
                }),
                path: file.path,
            })
            .collect()
    }

    /// Only Discord folders that exist. Nothing is created for one that is absent.
    fn files(&self) -> Vec<ProfileFile> {
        let record = |folder: &str, kind: &str| self.records.join(format!("{folder}-{kind}.json"));
        let launchers = CHANNELS
            .iter()
            .filter(|[_, folder, ..]| self.local.join(folder).is_dir())
            .map(|[_, folder, ..]| ProfileFile {
                kind: Kind::Launcher,
                path: self.local.join(folder).join("launcher_settings.toml"),
                record: record(folder, "launcher"),
            });
        let settings = CHANNELS
            .iter()
            .filter(|[folder, ..]| self.roaming.join(folder).is_dir())
            .map(|[folder, ..]| ProfileFile {
                kind: Kind::Settings,
                path: self.roaming.join(folder).join("settings.json"),
                record: record(folder, "settings"),
            });
        launchers.chain(settings).collect()
    }

    /// Closes and reopens each Discord of this profile that is running. With none running it
    /// opens the stable one, as the original did.
    pub fn restart_discord(&self) -> Restart {
        match processes() {
            Ok(processes) => self.restart(&processes, control::stop, |shortcuts| {
                sleep(Duration::from_secs(1));
                self.reopen(shortcuts)
            }),
            Err(error) => Restart::Failed(crate::reason(&error)),
        }
    }

    /// What was running is reopened even when a process would not stop, so no Discord is
    /// left closed. The first failure is what gets reported.
    fn restart(
        &self,
        processes: &[Running],
        mut stop: impl FnMut(&Target) -> Result<(), ControlError>,
        reopen: impl FnOnce(&[&str]) -> Restart,
    ) -> Restart {
        let mut shortcuts = Vec::new();
        let mut failed = None;
        for [_, folder, program, shortcut] in CHANNELS {
            // Only programs installed in this profile, so nothing else of that name is touched.
            let Ok(root) = fs::canonicalize(self.local.join(folder)) else {
                continue;
            };
            let root = root.to_string_lossy().to_lowercase();
            let root = format!("{}\\", root.trim_start_matches(r"\\?\"));
            let ours: Vec<_> = processes
                .iter()
                .filter(|p| p.image.to_lowercase().starts_with(&root))
                .collect();
            let running = ours.iter().any(|p| {
                Path::new(&p.image)
                    .file_name()
                    .is_some_and(|name| name.eq_ignore_ascii_case(program))
            });
            // Its updater goes too, running Discord or not.
            for process in ours {
                if let Err(error) = stop(&process.target) {
                    failed.get_or_insert(error);
                }
            }
            if running {
                shortcuts.push(shortcut);
            }
        }
        if shortcuts.is_empty() {
            let [_, _, _, stable] = CHANNELS[0];
            shortcuts.push(stable);
        }
        let reopened = reopen(&shortcuts);
        match failed {
            Some(error) => Restart::Failed(error.to_string()),
            None => reopened,
        }
    }

    fn reopen(&self, shortcuts: &[&str]) -> Restart {
        let menu = self
            .roaming
            .join(r"Microsoft\Windows\Start Menu\Programs\Discord Inc");
        let Some(windows) = std::env::var_os("SystemRoot") else {
            return Restart::Failed("the Windows folder is unknown".into());
        };
        let explorer = Path::new(&windows).join("explorer.exe");
        let mut reopened = false;
        let mut failed = None;
        for shortcut in shortcuts.iter().map(|name| menu.join(name)) {
            if shortcut.is_file() {
                // Through Explorer, as the original did, so it starts as from the Start menu.
                match Command::new(&explorer).arg(&shortcut).spawn() {
                    Ok(_) => reopened = true,
                    Err(error) => failed = Some(crate::reason(&error)),
                }
            }
        }
        if let Some(why) = failed {
            Restart::Failed(why)
        } else if reopened {
            Restart::Reopened
        } else {
            Restart::NoShortcut
        }
    }
}

/// Applies `rule` to one file: atomically, keeping its permissions, and starting over if
/// someone else writes it in between.
pub fn rewrite(
    path: &Path,
    record_path: &Path,
    mut rule: impl FnMut(Option<&[u8]>, &Record) -> Result<Edit, Refused>,
) -> Result<Outcome, ProfileError> {
    if elevated_by_uac()? {
        return Err(ProfileError::Elevated);
    }
    let stored = load(record_path)?;
    for _ in 0..ATTEMPTS {
        let before = read(path)?;
        let edit = rule(before.as_deref(), &stored)?;
        if edit.write == Write::Keep {
            save(record_path, &edit.record)?;
            return Ok(Outcome::Unchanged);
        }
        // Remember first: after a crash past the write we must still know what to give back.
        save(record_path, &both(&edit.record, &stored))?;
        match commit(path, before.as_deref(), &edit.write) {
            Ok(true) => {
                save(record_path, &edit.record)?;
                return Ok(match edit.write {
                    Write::Delete => Outcome::Removed,
                    _ => Outcome::Written,
                });
            }
            Ok(false) => save(record_path, &stored)?,
            Err(error) => {
                save(record_path, &stored)?;
                return Err(error);
            }
        }
    }
    Err(ProfileError::Changing)
}

/// `None` when there is no file.
fn read(path: &Path) -> Result<Option<Vec<u8>>, ProfileError> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// False when the file no longer holds `expected`, and nothing was written.
fn commit(path: &Path, expected: Option<&[u8]>, write: &Write) -> Result<bool, ProfileError> {
    let unchanged = || Ok::<_, ProfileError>(read(path)?.as_deref() == expected);
    match write {
        Write::Keep => Ok(true),
        Write::Delete => {
            if !unchanged()? {
                return Ok(false);
            }
            fs::remove_file(path)?;
            Ok(true)
        }
        Write::Replace(bytes) => {
            let mut name = path.as_os_str().to_owned();
            name.push(format!(".{}.VasleshKon.tmp", std::process::id()));
            let temporary = PathBuf::from(name);
            let replaced = (|| {
                let mut file = fs::File::create(&temporary)?;
                file.write_all(bytes)?;
                file.sync_all()?;
                drop(file);
                if !unchanged()? {
                    return Ok(false);
                }
                replace(&temporary, path, expected.is_some())
            })();
            if !matches!(replaced, Ok(true)) {
                // Ours, and never read by anyone.
                let _ = fs::remove_file(&temporary);
            }
            replaced
        }
    }
}

/// `ReplaceFileW` keeps the old file's permissions and attributes. A new file is only moved
/// into place if nothing appeared there meanwhile.
fn replace(from: &Path, to: &Path, exists: bool) -> Result<bool, ProfileError> {
    let wide = |path: &Path| -> Vec<u16> { path.as_os_str().encode_wide().chain([0]).collect() };
    let (from, to) = (wide(from), wide(to));
    // SAFETY: both paths are null-terminated, and the unused arguments may be null.
    let ok = unsafe {
        if exists {
            ReplaceFileW(to.as_ptr(), from.as_ptr(), null(), 0, null(), null())
        } else {
            MoveFileExW(from.as_ptr(), to.as_ptr(), 0)
        }
    };
    if ok != 0 {
        return Ok(true);
    }
    let error = io::Error::last_os_error();
    if !exists && error.raw_os_error() == Some(ERROR_ALREADY_EXISTS as i32) {
        return Ok(false);
    }
    Err(error.into())
}

/// The new record followed by what the old one still covers, for the moment of writing.
fn both(new: &Record, old: &Record) -> Record {
    let mut record = new.clone();
    let extra = old.changes.iter().filter(|c| !new.changes.contains(c));
    record.changes.extend(extra.cloned());
    record.created = record.created.or_else(|| old.created.clone());
    record
}

/// A missing or damaged record is an empty one: the rules still know our own values by sight.
/// Any program of the user can edit it, so only what we could have written is taken from it.
fn load(path: &Path) -> Result<Record, ProfileError> {
    if fs::metadata(path).is_ok_and(|file| file.len() > MAX_RECORD_BYTES) {
        return Ok(Record::default());
    }
    let Some(bytes) = read(path)? else {
        return Ok(Record::default());
    };
    let mut record = serde_json::from_slice(&bytes)
        .ok()
        .and_then(|value| from_json(&value))
        .unwrap_or_default();
    record.changes.retain(|change| {
        OUR_KEYS.contains(&change.key.as_str()) && change.before.as_deref().is_none_or(is_one_value)
    });
    // We only ever create a file over nothing or over blank space.
    record.created.take_if(|created| {
        created.before.as_deref().is_some_and(|before| {
            let before = before.strip_prefix(b"\xef\xbb\xbf").unwrap_or(before);
            !before.iter().all(u8::is_ascii_whitespace)
        })
    });
    Ok(record)
}

/// Whether a stored value is a single scalar, so putting it back cannot add keys or lines.
fn is_one_value(value: &[u8]) -> bool {
    if value.len() > 2048 || value.contains(&b'\n') || value.contains(&b'\r') {
        return false;
    }
    match value {
        // A TOML literal string.
        [b'\'', inner @ .., b'\''] => !inner.contains(&b'\''),
        _ => serde_json::from_slice::<Value>(value)
            .is_ok_and(|value| !value.is_object() && !value.is_array()),
    }
}

fn save(path: &Path, record: &Record) -> Result<(), ProfileError> {
    if *record == Record::default() {
        return match fs::remove_file(path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error.into()),
            _ => Ok(()),
        };
    }
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let temporary = path.with_extension("tmp");
    fs::write(&temporary, to_json(record).to_string())?;
    fs::rename(&temporary, path)?;
    Ok(())
}

fn to_json(record: &Record) -> Value {
    let changes: Vec<_> = record
        .changes
        .iter()
        .map(|c| json!({ "key": c.key, "before": c.before, "after": c.after }))
        .collect();
    let created = record
        .created
        .as_ref()
        .map(|c| json!({ "before": c.before, "after": c.after }));
    json!({ "changes": changes, "created": created })
}

fn from_json(value: &Value) -> Option<Record> {
    let bytes = |value: &Value| -> Option<Vec<u8>> {
        value
            .as_array()?
            .iter()
            .map(|byte| u8::try_from(byte.as_u64()?).ok())
            .collect()
    };
    let optional = |value: &Value| match value {
        Value::Null => Some(None),
        value => bytes(value).map(Some),
    };
    let changes = value["changes"]
        .as_array()?
        .iter()
        .map(|change| {
            Some(Change {
                key: change["key"].as_str()?.into(),
                before: optional(&change["before"])?,
                after: bytes(&change["after"])?,
            })
        })
        .collect::<Option<_>>()?;
    let created = match &value["created"] {
        Value::Null => None,
        created => Some(Created {
            before: optional(&created["before"])?,
            after: bytes(&created["after"])?,
        }),
    };
    Some(Record { changes, created })
}

/// True only for the elevated half of a split account. With UAC off, or for a standard user,
/// the process is the user's own.
pub(crate) fn elevated_by_uac() -> io::Result<bool> {
    // SAFETY: the token handle is checked before it is owned, and the output is a plain integer
    // of the size passed.
    unsafe {
        let mut token = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return Err(io::Error::last_os_error());
        }
        let token = OwnedHandle::from_raw_handle(token);
        let mut kind = 0i32;
        let size = size_of::<i32>() as u32;
        let buffer = (&raw mut kind).cast::<c_void>();
        let token = token.as_raw_handle();
        if GetTokenInformation(token, TokenElevationType, buffer, size, &mut 0) == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(kind == TokenElevationTypeFull)
    }
}

struct Running {
    image: String,
    target: Target,
}

/// The processes this user may query, each with its program path and start time read through
/// one handle.
fn processes() -> io::Result<Vec<Running>> {
    // SAFETY: the snapshot handle is checked before it is owned, `entry` carries its own size,
    // and the path buffer's length is passed with it.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let snapshot = OwnedHandle::from_raw_handle(snapshot);
        let mut entry: PROCESSENTRY32W = zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut found = Vec::new();
        let mut more = Process32FirstW(snapshot.as_raw_handle(), &mut entry);
        while more != 0 {
            let pid = entry.th32ProcessID;
            more = Process32NextW(snapshot.as_raw_handle(), &mut entry);
            let Ok(process) = control::open_process(pid, PROCESS_QUERY_LIMITED_INFORMATION) else {
                continue;
            };
            let mut path = [0u16; 1024];
            let mut length = path.len() as u32;
            let handle = process.as_raw_handle();
            if QueryFullProcessImageNameW(handle, 0, path.as_mut_ptr(), &mut length) == 0 {
                continue;
            }
            let Ok(started) = control::creation_time(&process) else {
                continue;
            };
            found.push(Running {
                image: String::from_utf16_lossy(&path[..length as usize]),
                target: Target::Process { pid, started },
            });
        }
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_process_that_will_not_stop_leaves_nothing_closed() {
        let root = std::env::temp_dir().join(format!("vk-restart-{}", std::process::id()));
        let local = root.join("local");
        let running: Vec<_> = [
            (1, "Discord", "Discord.exe"),
            (2, "Discord", "Discord.exe"),
            (3, "DiscordPTB", "DiscordPTB.exe"),
        ]
        .map(|(pid, folder, program)| {
            fs::create_dir_all(local.join(folder)).unwrap();
            let image = fs::canonicalize(local.join(folder)).unwrap().join(program);
            Running {
                image: image.to_string_lossy().trim_start_matches(r"\\?\").into(),
                target: Target::Process { pid, started: 1 },
            }
        })
        .into();
        let profile = Profile::new(root.join("roaming"), local, root.join("records"));

        let mut stopped = Vec::new();
        let mut reopened = Vec::new();
        let result = profile.restart(
            &running,
            |target| {
                stopped.push(target.clone());
                match target {
                    Target::Process { pid: 1, .. } => Err(ControlError::AccessDenied),
                    _ => Ok(()),
                }
            },
            |shortcuts| {
                reopened = shortcuts.iter().map(ToString::to_string).collect();
                Restart::Reopened
            },
        );
        assert_eq!(stopped.len(), 3);
        assert_eq!(reopened, ["Discord.lnk", "Discord PTB.lnk"]);

        // Only an updater runs: it is stopped, and the stable Discord is opened.
        let updater = [Running {
            image: fs::canonicalize(profile.local.join("DiscordPTB"))
                .unwrap()
                .join("Update.exe")
                .to_string_lossy()
                .trim_start_matches(r"\\?\")
                .into(),
            target: Target::Process { pid: 4, started: 1 },
        }];
        for running in [&updater[..], &[]] {
            let mut ended = 0;
            let mut opened = Vec::new();
            profile.restart(
                running,
                |_| {
                    ended += 1;
                    Ok(())
                },
                |shortcuts| {
                    opened = shortcuts.iter().map(ToString::to_string).collect();
                    Restart::Reopened
                },
            );
            assert_eq!(
                (ended, opened),
                (running.len(), vec!["Discord.lnk".to_owned()])
            );
        }
        assert_eq!(reopened, ["Discord.lnk", "Discord PTB.lnk"]);
        assert_eq!(
            result,
            Restart::Failed(ControlError::AccessDenied.to_string())
        );
    }
}
