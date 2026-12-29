//! Carries out `vk_core::install` on Windows (B-006, B-007, B-020).
//!
//! Every step first looks whether it is already done, because an interrupted run repeats steps.
//! Whatever the journal or an undo relies on is flushed to the disk before the next action.

use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions};
use std::hash::{BuildHasher, Hasher, RandomState};
use std::io::{self, ErrorKind, Write};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::thread;
use std::time::{Duration, Instant};

use vk_core::config::ServiceConfig;
use vk_core::hosts;
use vk_core::install::{
    Action, Before, Cause, Check, Earlier, Event, Kind, Outcome, Refusal, Run, Step, check_owner,
    is_finished_removal,
};
use vk_core::ports::Observer;
use vk_core::preflight::{
    self, Flags, Line, Operation, PortOwner, Preflight, Reply, Target as Stop,
};
use vk_core::resolver::build_query;
use vk_core::services::Service;
use vk_core::status::{
    BridgeState, Fact, Facts, Process, Startup, Unreadable, evaluate, port_conflict,
};
use windows_sys::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_SERVICE_ALREADY_RUNNING, ERROR_SERVICE_DOES_NOT_EXIST,
    ERROR_SERVICE_MARKED_FOR_DELETE, ERROR_SHARING_VIOLATION, LocalFree,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    SE_FILE_OBJECT, SetNamedSecurityInfoW,
};
use windows_sys::Win32::Security::{
    ACL, DACL_SECURITY_INFORMATION, GetSecurityDescriptorDacl, GetSecurityDescriptorOwner,
    GetTokenInformation, OWNER_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION, PSID,
    SECURITY_ATTRIBUTES, TOKEN_ELEVATION, TOKEN_QUERY, TOKEN_USER, TokenElevation, TokenUser,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateDirectoryW, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT,
    MOVEFILE_DELAY_UNTIL_REBOOT, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
};
use windows_sys::Win32::System::Services::*;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};

use crate::control;
use crate::desktop::{self, Profiles};
use crate::dns_policy::{self, Cloudflare, Rule, System};
use crate::dns_windows::security_software;
use crate::observe::{SETUP_JOURNAL, WindowsObserver};
use crate::package;
use crate::reason;
use crate::routing;
use crate::tasks::{Task, Tasks, runs_legacy_script, tray_xml};

const EXE: &str = "VasleshKon-service.exe";
const CLI: &str = "vasleshkon-cli.exe";
const BATCH: &str = "VasleshKon.bat";
/// The folder of the window, below that of the service.
const APP: &str = "App";
pub(crate) const LEDGER: &str = "ledger.txt";
const DNS_BACKUP: &str = "VasleshKon-sysdns.json";
const CONFIG: &str = "service.conf";
const TRAY_TASK: &str = "VasleshKon Tray";
const DISPLAY_NAME: &str = "VasleshKon Proxy";
const ACCOUNT: &str = r"NT AUTHORITY\LocalService";
/// Restart after 5, 15 and 60 seconds, and forget failures after a day.
const RECOVERY: [u32; 3] = [5_000, 15_000, 60_000];
const RECOVERY_RESET: u32 = 86_400;

/// Program files the original and this version install. Nothing else is ever deleted.
const PROGRAM_FILES: [&str; 10] = [
    EXE,
    CONFIG,
    BATCH,
    "VasleshKon.ps1",
    "VasleshKon-gui.ps1",
    "VasleshKon-proxy.ps1",
    "VasleshKon-proxy.cs",
    "VasleshKon-service.cs",
    "VasleshKon-service-install.ps1",
    "VasleshKon.ico",
];

/// Administrators own it, and only they and the system change it. Users and the service read.
const FOLDER_ACCESS: &str =
    "O:BAD:P(A;OICI;FA;;;BA)(A;OICI;FA;;;SY)(A;OICI;0x1200a9;;;BU)(A;OICI;0x1200a9;;;LS)";
/// The same, and the service writes its log and method.
const DATA_ACCESS: &str =
    "O:BAD:P(A;OICI;FA;;;BA)(A;OICI;FA;;;SY)(A;OICI;0x1200a9;;;BU)(A;OICI;0x1301bf;;;LS)";
/// The service has no business with the journal and the backup.
const SETUP_ACCESS: &str = "O:BAD:P(A;OICI;FA;;;BA)(A;OICI;FA;;;SY)(A;OICI;0x1200a9;;;BU)";

const START_CHECKS: u32 = 40;
const START_PAUSE: Duration = Duration::from_millis(500);
const EXIT_WAIT: Duration = Duration::from_secs(10);
/// The original's service takes up to 20 seconds to start.
const SETTLE_WAIT: Duration = Duration::from_secs(30);
const EXIT_PAUSE: Duration = Duration::from_millis(250);
/// How long another program, such as a virus scanner, may hold a file.
const HELD_WAIT: Duration = Duration::from_secs(3);
const HELD_PAUSE: Duration = Duration::from_millis(100);

/// The real names and places a setup touches. The fields are private, so nobody can point one at
/// the real machine without passing the checks in `real`.
pub struct Target {
    install_dir: PathBuf,
    system_root: PathBuf,
    service: String,
    legacy_task: String,
    /// The service program to install. The package is the folder around it.
    program: PathBuf,
}

impl Target {
    /// Refuses unless this is the elevated product. No test program on a development machine gets
    /// past this.
    pub fn real() -> io::Result<Self> {
        let program = std::env::current_exe()?;
        let name = program.file_name().and_then(OsStr::to_str).unwrap_or("");
        let refuse = |why: &str| Err(io::Error::new(ErrorKind::PermissionDenied, why.to_owned()));
        let known = is_product(name);
        #[cfg(feature = "sandbox-test")]
        let known = known || is_fault_test(name, in_sandbox());
        if let Err(why) = may_touch_the_machine(known, is_elevated()?) {
            return refuse(why);
        }
        let observer = WindowsObserver::from_env().map_err(io::Error::other)?;
        // The copy in `App` may, because its program and the installed one are two files.
        let program = program.with_file_name(EXE);
        if same_path(&program, &observer.install_dir.join(EXE)) {
            return refuse("The setup cannot replace the program it runs from.");
        }
        Ok(Self {
            install_dir: observer.install_dir,
            system_root: observer.system_root,
            service: observer.service_name,
            legacy_task: observer.legacy_task_name,
            program,
        })
    }

    /// The observer for exactly these names.
    fn observer(&self) -> WindowsObserver {
        WindowsObserver {
            install_dir: self.install_dir.clone(),
            system_root: self.system_root.clone(),
            service_name: self.service.clone(),
            legacy_task_name: self.legacy_task.clone(),
        }
    }

    fn hosts(&self) -> PathBuf {
        self.system_root.join(r"System32\drivers\etc\hosts")
    }

    fn exe(&self) -> PathBuf {
        self.install_dir.join(EXE)
    }

    pub fn setup_dir(&self) -> PathBuf {
        self.install_dir.join("Setup")
    }

    /// Creates the protected folder for the journal and the ledger.
    pub fn prepare_storage(&self) -> io::Result<PathBuf> {
        // Otherwise it would succeed halfway and leave a folder its own creator cannot delete.
        if !is_elevated()? {
            return Err(ErrorKind::PermissionDenied.into());
        }
        secure_folder(&self.install_dir, FOLDER_ACCESS)?;
        secure_folder(&self.setup_dir(), SETUP_ACCESS)?;
        Ok(self.setup_dir())
    }

    fn app(&self) -> PathBuf {
        self.install_dir.join(APP)
    }

    /// The DNS settings from before the Cloudflare choice. After an upgrade that is the original's
    /// file in the install folder. Only administrators can change either.
    pub fn system_dns_backup(&self) -> PathBuf {
        let originals = self.install_dir.join(DNS_BACKUP);
        let ours = self.setup_dir().join(DNS_BACKUP);
        if !ours.exists() && originals.exists() {
            originals
        } else {
            ours
        }
    }

    pub fn empty_log(&self) -> io::Result<()> {
        empty_file(&self.install_dir.join(r"Data\VasleshKon.log"))
    }

    /// Deletes what only a setup needs, once nothing is installed and no journal is left. Whatever
    /// else is in these folders stays, and so do they.
    pub fn tidy(&self) {
        let is_needed = |path: &Path| exists(path).unwrap_or(true);
        if is_needed(&self.exe()) || is_needed(&journal_path(self)) {
            return;
        }
        let _ = remove_file(&self.setup_dir().join(LEDGER));
        let _ = fs::remove_dir(self.setup_dir());
        let _ = fs::remove_dir(&self.install_dir);
    }
}

fn is_product(program: &str) -> bool {
    program.eq_ignore_ascii_case(EXE) || program.eq_ignore_ascii_case(CLI)
}

/// The program for fault injection, which counts only in the disposable VM. Never in a release.
#[cfg(feature = "sandbox-test")]
fn is_fault_test(program: &str, sandbox: bool) -> bool {
    sandbox && program.eq_ignore_ascii_case("setup-test.exe")
}

#[cfg(feature = "sandbox-test")]
fn in_sandbox() -> bool {
    Path::new(r"C:\vm\payload").is_dir()
        && std::env::var("USERNAME").is_ok_and(|user| user == "WDAGUtilityAccount")
}

/// The guard of `Target::real`.
fn may_touch_the_machine(known: bool, elevated: bool) -> Result<(), &'static str> {
    if !known {
        return Err("Only a VasleshKon program can run the setup.");
    }
    if !elevated {
        return Err("The setup needs administrator rights.");
    }
    Ok(())
}

/// How the run talks to whoever started it.
pub trait Ui {
    fn heading(&self, text: &str);
    fn line(&self, line: &Line);
    /// `names` is exactly what `Reply::StopConflicts` would stop. It may be empty.
    fn ask_conflicts(&self, names: Vec<String>) -> Reply;
    fn ask_port(&self, owner: &PortOwner) -> Reply;
    fn is_cancelled(&self) -> bool;
}

#[derive(Clone, Copy, Debug)]
pub enum Moment<'a> {
    Before,
    /// Comes before `After` when the action did not work.
    Failed(&'a io::Error),
    After,
}

/// Where the running setup notes its steps.
pub fn journal_path(target: &Target) -> PathBuf {
    target.install_dir.join(SETUP_JOURNAL)
}

/// What to install, and for whom.
pub struct Request {
    pub kind: Kind,
    /// The new settings. Not used for removing.
    pub config: ServiceConfig,
    pub flags: Flags,
    /// SID of the desktop user, who gets the tray. Not of whoever approved the elevation.
    pub user: String,
    /// Written into the hosts block, `yyyy-MM-dd HH:mm`.
    pub installed: String,
    /// Whether a child process with the rights of the desktop user changes Discord's settings. The
    /// window does that itself, so its helper leaves them alone.
    pub change_profiles: bool,
}

/// Runs one operation to its end. An open journal is finished first, and then `request` starts,
/// unless that already failed. `watch` sees every action before and after it happens.
pub fn carry_out(
    target: Target,
    request: Request,
    ui: &dyn Ui,
    watch: &mut dyn FnMut(Moment, &Action),
) -> io::Result<Outcome> {
    let mut carrier = Carrier {
        target,
        request,
        ui,
        dns: &dns_policy::Windows,
        last_error: None,
    };
    if let Some(outcome) = carrier.resume(watch)?
        && let Outcome::Unfinished(_) = outcome
    {
        return Ok(outcome);
    }
    // The rollback above may just have started the earlier service, which would look stopped.
    registration::settle(&carrier.target.service);
    let run = Run::new(&operation_name(), carrier.request.kind);
    Ok(carrier.drive(run, watch))
}

/// Finishes an interrupted setup and starts nothing new. `None` if there is none.
pub fn resume(
    target: Target,
    request: Request,
    ui: &dyn Ui,
    watch: &mut dyn FnMut(Moment, &Action),
) -> io::Result<Option<Outcome>> {
    let mut carrier = Carrier {
        target,
        request,
        ui,
        dns: &dns_policy::Windows,
        last_error: None,
    };
    carrier.resume(watch)
}

/// A change that needs no journal, because stopping halfway leaves nothing broken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Start(Flags),
    Stop,
    /// Cloudflare for the whole system, or the settings from before it.
    SystemDns {
        cloudflare: bool,
    },
}

/// Why a `Change` did not work. `Ui` has already been told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    Refused(Refusal),
    /// An interrupted setup has to be finished first.
    SetupOpen,
    NotStarted,
    /// The service did not start because another program holds port 443.
    PortTaken,
    NotStopped,
    /// The system DNS is as it was, because there is no adapter or Cloudflare does not answer.
    DnsUnchanged,
    DnsNotRestored,
}

impl Trouble {
    /// The exit code of the original's command line.
    pub fn exit_code(self) -> u8 {
        match self {
            Self::Refused(refusal) => Outcome::Refused(refusal).exit_code(),
            Self::NotStarted | Self::PortTaken => 7,
            Self::DnsUnchanged => 0,
            Self::SetupOpen | Self::NotStopped | Self::DnsNotRestored => 1,
        }
    }
}

pub fn change(target: Target, change: Change, ui: &dyn Ui) -> Result<(), Trouble> {
    let flags = match change {
        Change::Start(flags) => flags,
        _ => Flags::default(),
    };
    // The installed settings name what `confirm_ready` asks the local DNS for.
    let config = fs::read(target.install_dir.join(CONFIG)).ok();
    let config = config.and_then(|bytes| ServiceConfig::parse_bytes(&bytes).ok());
    let mut carrier = Carrier {
        target,
        request: Request {
            kind: Kind::Install,
            config: config.unwrap_or_default(),
            flags,
            user: String::new(),
            installed: String::new(),
            change_profiles: false,
        },
        ui,
        dns: &dns_policy::Windows,
        last_error: None,
    };
    match change {
        Change::Start(_) => carrier.start(),
        Change::Stop => carrier.stop(),
        Change::SystemDns { cloudflare } => carrier.set_system_dns(cloudflare),
    }
}

struct Carrier<'a> {
    target: Target,
    request: Request,
    ui: &'a dyn Ui,
    /// `dns_policy::Windows`, except in tests.
    dns: &'a dyn System,
    /// The text of the last failure, for the final line.
    last_error: Option<String>,
}

impl Carrier<'_> {
    fn journal(&self) -> PathBuf {
        journal_path(&self.target)
    }

    fn backup(&self, name: &str) -> PathBuf {
        self.target.setup_dir().join("Backup").join(name)
    }

    fn resume(&mut self, watch: &mut dyn FnMut(Moment, &Action)) -> io::Result<Option<Outcome>> {
        let Some(text) = read(&self.journal())? else {
            return Ok(None);
        };
        let damaged = || io::Error::new(ErrorKind::InvalidData, "The setup journal is damaged.");
        let text = String::from_utf8(text).map_err(|_| damaged())?;
        let Some(run) = Run::resume(&text).map_err(|_| damaged())? else {
            // It may have ended between closing the journal and cleaning up.
            let _ = self.discard();
            if is_finished_removal(&text) {
                self.forget();
            }
            return Ok(None);
        };
        self.info("Finishing the setup that was interrupted.");
        // After the commit point the steps follow the settings that were installed then.
        if let Ok(bytes) = fs::read(self.target.install_dir.join(CONFIG))
            && let Ok(config) = ServiceConfig::parse_bytes(&bytes)
        {
            let wanted = std::mem::replace(&mut self.request.config, config);
            let outcome = self.drive(run, watch);
            self.request.config = wanted;
            return Ok(Some(outcome));
        }
        Ok(Some(self.drive(run, watch)))
    }

    /// After a finished removal.
    fn forget(&self) {
        let _ = remove_file(&self.journal());
        self.target.tidy();
    }

    fn drive(&mut self, mut run: Run, watch: &mut dyn FnMut(Moment, &Action)) -> Outcome {
        let mut event = Event::Ok;
        loop {
            if self.ui.is_cancelled() {
                run.cancel();
            }
            let action = run.next(event);
            watch(Moment::Before, &action);
            let result = match &action {
                Action::Finish(outcome) => {
                    self.report(outcome, run.kind());
                    if run.kind() == Kind::Remove && matches!(outcome, Outcome::Done { .. }) {
                        self.forget();
                    }
                    return outcome.clone();
                }
                Action::Check(check) => self.check(*check, run.kind()),
                Action::Begin(text) => self.begin(text).map(|()| Event::Ok),
                Action::Append(text) => append(&self.journal(), text).map(|()| Event::Ok),
                Action::Do(step) => self.apply(*step).map(|()| Event::Ok),
                Action::Undo(step) => match run.before() {
                    Some(before) => self.undo(*step, before).map(|()| Event::Ok),
                    None => Err(unreadable("setup journal")),
                },
                Action::Discard => self.discard().map(|()| Event::Ok),
            };
            event = result.unwrap_or_else(|e| {
                watch(Moment::Failed(&e), &action);
                self.last_error = Some(reason(&e));
                Event::Failed
            });
            watch(Moment::After, &action);
        }
    }

    fn info(&self, text: &str) {
        self.ui.line(&Line::Info(text.into()));
    }

    fn bad(&self, text: &str) {
        self.ui.line(&Line::Bad(text.into()));
    }

    // Checks

    fn check(&mut self, check: Check, kind: Kind) -> io::Result<Event> {
        Ok(match check {
            Check::Preflight => {
                self.ui.heading("Checks");
                self.preflight(Operation::Install)
            }
            Check::Owner => {
                let facts = self.target.observer().observe();
                match check_owner(kind, &facts, self.is_redirected()) {
                    Err(refusal) => Event::Refused(refusal),
                    Ok(()) => Event::Observed(self.before(&facts)?),
                }
            }
        })
    }

    fn preflight(&mut self, operation: Operation) -> Event {
        let version = control::windows_version();
        let mut preflight = Preflight::new(operation, version, self.request.flags);
        let mut reply = Reply::Begin;
        loop {
            let facts = self.target.observer().observe();
            let Ok((lines, step)) = preflight.next(reply, &facts, &control::process_started) else {
                return Event::Refused(Refusal::Unreadable);
            };
            for line in &lines {
                self.ui.line(line);
            }
            reply = match step {
                preflight::Step::Go => return Event::Ok,
                preflight::Step::Cancelled => return Event::Refused(Refusal::Cancelled),
                preflight::Step::Refuse { exit, .. } => {
                    return Event::Refused(Refusal::Preflight(exit));
                }
                preflight::Step::AskConflicts(conflicts) => {
                    // One without a target is never stopped, so a yes must not seem to cover it.
                    let mut names: Vec<String> = Vec::new();
                    for conflict in conflicts.into_iter().filter(|c| c.target.is_some()) {
                        if !names.contains(&conflict.name) {
                            names.push(conflict.name);
                        }
                    }
                    self.ui.ask_conflicts(names)
                }
                preflight::Step::StopConflicts(conflicts) => {
                    for conflict in &conflicts {
                        let result = conflict.target.as_ref().map(|target| {
                            control::stop(target).and_then(|()| control::disable(target))
                        });
                        self.ui.line(&match result {
                            Some(Ok(())) => conflict.stopped(),
                            Some(Err(e)) => conflict.not_stopped(&e.to_string()),
                            None => conflict.not_stopped("It could not be identified."),
                        });
                    }
                    Reply::ConflictsStopped
                }
                preflight::Step::AskPort(owner) => self.ui.ask_port(&owner),
                preflight::Step::StopPort(owner) => {
                    let result = control::stop(&owner.target)
                        .and_then(|()| control::make_manual(&owner.target));
                    match &result {
                        Ok(()) => owner.stopped().iter().for_each(|line| self.ui.line(line)),
                        Err(e) => self.ui.line(&owner.not_stopped(&e.to_string())),
                    }
                    Reply::PortStopped(result.is_ok() && self.port_becomes_free())
                }
            };
        }
    }

    fn port_becomes_free(&self) -> bool {
        (0..preflight::PORT_CHECKS).any(|_| {
            let facts = self.target.observer().observe();
            let free = facts.listeners.is_ok_and(|listeners| {
                let taken = |l: &vk_core::status::Listener| {
                    l.address.port() == vk_core::status::PROXY_PORT
                        && (l.address.ip().is_loopback() || l.address.ip().is_unspecified())
                };
                !listeners.iter().any(taken)
            });
            if !free {
                thread::sleep(Duration::from_millis(preflight::PORT_CHECK_MILLIS));
            }
            free
        })
    }

    /// Whether a folder we write to is a link that could lead somewhere else.
    fn is_redirected(&self) -> Fact<bool> {
        let folder = &self.target.install_dir;
        for path in [
            folder,
            &folder.join("Data"),
            &self.target.setup_dir(),
            &self.target.app(),
        ] {
            match fs::symlink_metadata(path) {
                Ok(data) if data.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 => {
                    return Ok(true);
                }
                Ok(_) => {}
                Err(e) if e.kind() == ErrorKind::NotFound => {}
                Err(_) => return Err(Unreadable),
            }
        }
        Ok(false)
    }

    fn before(&self, facts: &Facts) -> io::Result<Before> {
        let state = |running| {
            if running {
                Earlier::Running
            } else {
                Earlier::Stopped
            }
        };
        let service = facts.service.as_ref().map_err(|_| unreadable("service"))?;
        let tasks = Tasks::connect()?;
        let task = |found: Option<Task>| found.map_or(Earlier::Absent, |task| state(task.running));
        Ok(Before {
            service: service
                .as_ref()
                .map_or(Earlier::Absent, |service| state(service.running)),
            legacy: task(self.legacy(&tasks)?),
            tray: task(self.tray(&tasks)?),
            program: exists(&self.target.exe())?,
            config: exists(&self.target.install_dir.join(CONFIG))?,
        })
    }

    /// The task of an older version, if it is really that.
    fn legacy(&self, tasks: &Tasks) -> io::Result<Option<Task>> {
        let root = &self.target.system_root;
        let found = tasks.find(&self.target.legacy_task)?;
        Ok(found.filter(|task| task.is_legacy_proxy(root)))
    }

    fn tray(&self, tasks: &Tasks) -> io::Result<Option<Task>> {
        let exe = self.target.exe();
        Ok(tasks.find(TRAY_TASK)?.filter(|task| task.is_tray(&exe)))
    }

    // The journal

    fn begin(&mut self, text: &str) -> io::Result<()> {
        self.target.prepare_storage()?;
        // Left over from a run whose journal is closed.
        self.discard()?;
        secure_folder(&self.target.setup_dir().join("Backup"), SETUP_ACCESS)?;
        write_file(&self.journal(), text.as_bytes())
    }

    fn discard(&mut self) -> io::Result<()> {
        for name in [EXE, CONFIG] {
            remove_file(&staged(&self.target.install_dir.join(name)))?;
        }
        match fs::remove_dir_all(self.target.setup_dir().join("Backup")) {
            Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    // Steps

    fn new_program(&self) -> io::Result<Vec<u8>> {
        // The case after a removal by the window from `App`, which is still open.
        read(&self.target.program)?.ok_or_else(|| {
            let text = "The program files are missing. Extract the ZIP again.";
            io::Error::new(ErrorKind::NotFound, text)
        })
    }

    fn apply(&mut self, step: Step) -> io::Result<()> {
        let folder = self.target.install_dir.clone();
        match step {
            Step::BackUp => self.back_up(),
            Step::Stage => {
                self.ui.heading("Windows service");
                secure_folder(&folder.join("Data"), DATA_ACCESS)?;
                write_file(&staged(&self.target.exe()), &self.new_program()?)?;
                let config = self.request.config.to_file_text();
                write_file(&staged(&folder.join(CONFIG)), config.as_bytes())
            }
            Step::StopOwner => self.stop_owner(),
            Step::ReplaceProgram => self.put(EXE, &self.new_program()?),
            Step::WriteConfig => {
                let config = self.request.config.to_file_text();
                self.put(CONFIG, config.as_bytes())
            }
            Step::Register => registration::create(
                &self.target.service,
                &self.target.exe(),
                self.request.config.manual_connect,
            ),
            Step::StartService => registration::start(&self.target.service),
            Step::ConfirmReady => {
                self.confirm_ready()?;
                let text = if self.request.config.manual_connect {
                    "Windows service installed for manual connection."
                } else {
                    "Windows service installed and set to start automatically."
                };
                self.ui.line(&Line::Ok(text.into()));
                Ok(())
            }
            Step::RouteHosts => self.route_hosts(),
            Step::RouteDns => {
                let result = self.route_dns();
                self.info("System DNS left unchanged. You can enable Cloudflare in Settings.");
                result
            }
            Step::InstallApp => {
                let package = self.target.program.parent().ok_or(ErrorKind::NotFound)?;
                secure_folder(&self.target.app(), FOLDER_ACCESS)?;
                package::install(package, &self.target.app())?;
                self.replace_old_scripts()
            }
            Step::RetireLegacy => self.remove_legacy(),
            Step::SetTray => self.set_tray(),
            Step::SetProfiles => {
                self.ui.heading("Apps");
                // Not what the settings say: Discord cannot update through a bridge that failed.
                let bridge = evaluate(&self.target.observer().observe()).bridge;
                let services = &self.request.config.services;
                self.change_profiles(if !services.contains(&Service::Discord) {
                    Profiles::Clear
                } else if bridge == Some(BridgeState::On) {
                    Profiles::BridgeOn
                } else {
                    Profiles::BridgeOff
                })
            }
            Step::ClearProfiles => self.change_profiles(Profiles::Clear),

            Step::DetachDns => match dns_policy::remove_rules(self.dns)? {
                left if left.is_empty() => self.flush_dns(),
                left => Err(io::Error::other(format!(
                    "DNS rules remain: {}",
                    left.join(", ")
                ))),
            },
            Step::DetachHosts => match routing::remove(&self.target.hosts()) {
                Ok(_) => self.flush_dns(),
                Err(e) => Err(self.hosts_blocked(&e)),
            },
            Step::RestoreSystemDns => {
                let backup = self.target.system_dns_backup();
                if !exists(&backup)? {
                    return Ok(());
                }
                dns_policy::restore(self.dns, &backup)
                    .map_err(|left| io::Error::other(left.join(", ")))
            }
            Step::RemoveTasks => {
                self.remove_legacy()?;
                let tasks = Tasks::connect()?;
                if self.tray(&tasks)?.is_some() {
                    tasks.stop(TRAY_TASK)?;
                    tasks.delete(TRAY_TASK)?;
                }
                Ok(())
            }
            Step::DeleteService => registration::delete(&self.target.service),
            Step::DeleteFiles => {
                for name in PROGRAM_FILES {
                    remove_file(&folder.join(name))?;
                }
                // Written beside the program, so no list names them, and they would keep the folder.
                for name in ["VasleshKon-setup.txt", "VasleshKon-report.txt"] {
                    let _ = remove_file(&self.target.app().join(name));
                }
                if package::remove(&self.target.app(), &delete_at_restart)? {
                    self.info("Some files are in use. Windows deletes them at the next restart.");
                }
                Ok(())
            }
        }
    }

    fn undo(&mut self, step: Step, before: Before) -> io::Result<()> {
        let folder = self.target.install_dir.clone();
        match step {
            Step::Stage => {
                remove_file(&staged(&self.target.exe()))?;
                remove_file(&staged(&folder.join(CONFIG)))?;
                if !before.program {
                    // Fails, as it should, unless the folder is empty.
                    let _ = fs::remove_dir(folder.join("Data"));
                }
                Ok(())
            }
            Step::StopOwner => self.start_earlier(before),
            Step::ReplaceProgram => self.put_back(EXE, before.program),
            Step::WriteConfig => self.put_back(CONFIG, before.config),
            Step::Register if before.service == Earlier::Absent => {
                registration::delete(&self.target.service)
            }
            Step::Register => match read(&self.backup("service.txt"))? {
                Some(saved) => registration::restore(&self.target.service, &saved),
                None => Err(unreadable("backup of the service")),
            },
            Step::RouteHosts | Step::DetachHosts => self.restore_hosts(),
            Step::RouteDns | Step::DetachDns => self.restore_rules(),
            _ => Ok(()),
        }
    }

    fn back_up(&mut self) -> io::Result<()> {
        let folder = &self.target.install_dir;
        for (from, name) in [
            (self.target.exe(), EXE),
            (folder.join(CONFIG), CONFIG),
            (self.target.hosts(), "hosts"),
        ] {
            if let Some(bytes) = read(&from)? {
                write_file(&self.backup(name), &bytes)?;
            }
        }
        let rules = dns_policy::own_rules(self.dns)?;
        let rules: String = rules.iter().map(format_rule).collect();
        write_file(&self.backup("rules.txt"), rules.as_bytes())?;
        if let Some(saved) = registration::save(&self.target.service)? {
            write_file(&self.backup("service.txt"), &saved)?;
        }
        let tasks = Tasks::connect()?;
        for (task, name) in [
            (self.legacy(&tasks)?, "legacy.xml"),
            (self.tray(&tasks)?, "tray.xml"),
        ] {
            if let Some(task) = task {
                write_file(&self.backup(name), task.xml.as_bytes())?;
            }
        }
        Ok(())
    }

    /// Moves the staged file into place, unless it is already there.
    fn put(&self, name: &str, wanted: &[u8]) -> io::Result<()> {
        let path = self.target.install_dir.join(name);
        if read(&path)?.as_deref() == Some(wanted) {
            return Ok(());
        }
        if read(&staged(&path))?.as_deref() != Some(wanted) {
            return Err(io::Error::other(format!(
                "The staged {name} is not intact."
            )));
        }
        replace(&staged(&path), &path)
    }

    fn put_back(&self, name: &str, existed: bool) -> io::Result<()> {
        let path = self.target.install_dir.join(name);
        if !existed {
            return remove_file(&path);
        }
        let old = read(&self.backup(name))?.ok_or_else(|| unreadable(name))?;
        if read(&path)?.as_ref() == Some(&old) {
            return Ok(());
        }
        write_file(&staged(&path), &old)?;
        replace(&staged(&path), &path)
    }

    fn stop_owner(&self) -> io::Result<()> {
        let tasks = Tasks::connect()?;
        if self.tray(&tasks)?.is_some() {
            tasks.stop(TRAY_TASK)?;
        }
        self.stop_proxy(&tasks)?;
        self.wait_for_exit(true)
    }

    fn stop_proxy(&self, tasks: &Tasks) -> io::Result<()> {
        let service = Stop::Service {
            name: self.target.service.clone(),
        };
        match control::stop(&service) {
            Ok(()) | Err(control::ControlError::NotFound) => {}
            Err(control::ControlError::Failed(code)) => {
                return Err(io::Error::from_raw_os_error(code as i32));
            }
            Err(e) => return Err(io::Error::other(e.to_string())),
        }
        if self.legacy(tasks)?.is_some() {
            tasks.stop(&self.target.legacy_task)?;
        }
        self.wait_for_exit(false)
    }

    /// Waits until an older version's proxy no longer runs, and the installed program if asked,
    /// which includes the tray. What is left after a moment is ended.
    fn wait_for_exit(&self, includes_program: bool) -> io::Result<()> {
        let start = Instant::now();
        loop {
            let facts = self.target.observer().observe();
            let processes = facts.processes.map_err(|_| unreadable("processes"))?;
            let exe = self.target.exe();
            let left: Vec<u32> = processes
                .iter()
                .filter(|p| p.pid != std::process::id())
                .filter(|p| {
                    let ours = includes_program
                        && p.name.eq_ignore_ascii_case("VasleshKon-service")
                        && image_path(p.pid).is_some_and(|path| same_path(&path, &exe));
                    ours || is_legacy_process(p)
                })
                .map(|p| p.pid)
                .collect();
            if left.is_empty() {
                return Ok(());
            }
            if start.elapsed() > EXIT_WAIT {
                return Err(io::Error::other(
                    "The service or tray process is still running.",
                ));
            }
            if start.elapsed() > EXIT_WAIT / 5 {
                for pid in left {
                    if let Some(started) = control::process_started(pid) {
                        // Seen again in the next round if it failed.
                        let _ = control::stop(&Stop::Process { pid, started });
                    }
                }
            }
            thread::sleep(EXIT_PAUSE);
        }
    }

    fn start_earlier(&self, before: Before) -> io::Result<()> {
        let tasks = Tasks::connect()?;
        if before.service == Earlier::Running {
            registration::start(&self.target.service)?;
            // The way back ends when it serves again. If it cannot, a repair must stay possible.
            registration::settle(&self.target.service);
            let service = self.target.observer().observe().service;
            if !matches!(service, Ok(Some(service)) if service.running) {
                self.bad("The earlier service did not start again. Click Repair.");
            }
        } else if before.legacy == Earlier::Running && self.legacy(&tasks)?.is_some() {
            tasks.start(&self.target.legacy_task)?;
        }
        if before.tray == Earlier::Running && self.tray(&tasks)?.is_some() {
            tasks.start(TRAY_TASK)?;
        }
        Ok(())
    }

    /// The service's own process holds the port, and local DNS sends a selected name to it.
    fn confirm_ready(&self) -> io::Result<()> {
        let host = self
            .request
            .config
            .services
            .first()
            .and_then(|service| service.zones().first())
            .ok_or(ErrorKind::InvalidInput)?;
        for _ in 0..START_CHECKS {
            let facts = self.target.observer().observe();
            let running = matches!(&facts.service, Ok(Some(service)) if service.running);
            if running && evaluate(&facts).actions.can_stop && local_dns_answers(host) {
                self.ui
                    .line(&Line::Ok("Windows background service running.".into()));
                return Ok(());
            }
            thread::sleep(START_PAUSE);
        }
        // Port 443 is only to blame if someone else has it.
        Err(match port_conflict(&self.target.observer().observe()) {
            Some(owner) => io::Error::new(
                ErrorKind::AddrInUse,
                format!("Port 443 is in use by: {owner}"),
            ),
            None => io::Error::other("The service did not get ready in time."),
        })
    }

    fn route_hosts(&self) -> io::Result<()> {
        let services = &Service::connected(&self.request.config.services);
        let names: Vec<_> = services.iter().map(|service| service.name()).collect();
        self.ui
            .heading(&format!("Routing: {}", names.join(" and ")));
        // Kept to tell our own text from a later edit when undoing.
        let written = self.backup("hosts.new");
        let result = routing::update(&self.target.hosts(), |current| {
            let applied = hosts::apply(current, services, &self.request.installed)?;
            // Without the copy, undoing still works by the rules for the block.
            let _ = write_file(&written, &applied.bytes);
            Ok((applied.bytes.clone(), applied))
        });
        match result {
            Ok(applied) => {
                self.ui.line(&Line::Ok(if applied.changed {
                    let count: usize = services.iter().map(|s| s.domains().len()).sum();
                    format!("Routed {count} addresses.")
                } else {
                    "The hosts entries are already correct. No changes needed.".into()
                }));
                Ok(())
            }
            Err(e) => Err(self.hosts_blocked(&e)),
        }
    }

    fn hosts_blocked(&self, error: &routing::HostsError) -> io::Error {
        self.bad("Could not write to the Windows hosts file.");
        self.name_security_software();
        io::Error::other(format!("hosts file: {error:?}"))
    }

    /// Only a hint, and only where there is something to point at.
    fn name_security_software(&self) {
        let names = security_software();
        if !names.is_empty() {
            self.info(&format!(
                "Installed security software: {}. Check Protection history.",
                names.join(", ")
            ));
        }
    }

    fn restore_hosts(&self) -> io::Result<()> {
        self.restore_hosts_file()?;
        self.flush_dns()
    }

    fn restore_hosts_file(&self) -> io::Result<()> {
        let old = read(&self.backup("hosts"))?.unwrap_or_default();
        let written = read(&self.backup("hosts.new"))?;
        let services = self.earlier_services();
        let result = routing::update(&self.target.hosts(), |current| {
            if current == old || written.as_deref() == Some(current) {
                return Ok((old.clone(), ()));
            }
            // Someone edited the file since. Keep that and only put our own part back.
            let cleaned = hosts::remove(current).bytes;
            Ok((
                match &services {
                    Some((services, installed)) => {
                        hosts::apply(&cleaned, services, installed)?.bytes
                    }
                    None => cleaned,
                },
                (),
            ))
        });
        result.map_err(|e| io::Error::other(format!("hosts file: {e:?}")))
    }

    /// The services and date of the block in the saved hosts file, if it had one.
    fn earlier_services(&self) -> Option<(Vec<Service>, String)> {
        let text = String::from_utf8_lossy(&read(&self.backup("hosts")).ok()??).into_owned();
        let value = |key: &str| {
            let line = text.lines().find_map(|line| line.strip_prefix(key))?;
            Some(line.trim().to_owned())
        };
        let names = value("# Services: ")?;
        let services: Vec<_> = Service::ALL
            .into_iter()
            .filter(|service| names.split(',').any(|name| name.trim() == service.name()))
            .collect();
        (!services.is_empty()).then(|| (services, value("# Installed: ").unwrap_or_default()))
    }

    fn route_dns(&self) -> io::Result<()> {
        self.ui.heading("Service DNS rules");
        let services = &Service::connected(&self.request.config.services);
        let system = self.dns;
        let number = (random() % 1_000_000) as u32;
        let set = dns_policy::set_rules(system, services).and_then(|()| self.flush_dns());
        let error = match set {
            Ok(()) if dns_policy::test_rules(system, services, number) => {
                let text = "VasleshKon will resolve DNS queries for the selected services.";
                self.ui.line(&Line::Ok(text.into()));
                return Ok(());
            }
            Ok(()) => io::Error::other("The DNS rule has no effect."),
            Err(error) => error,
        };
        // A rule that does not work would break the names it covers.
        let left = dns_policy::remove_rules(system)?;
        self.info("DNS rules are unavailable on this PC. Using hosts entries.");
        Err(match left.is_empty() {
            true => error,
            false => io::Error::other(format!("DNS rules remain: {}", left.join(", "))),
        })
    }

    fn restore_rules(&self) -> io::Result<()> {
        let saved = read(&self.backup("rules.txt"))?.ok_or_else(|| unreadable("DNS rules"))?;
        let saved = String::from_utf8_lossy(&saved).into_owned();
        let old: Vec<Rule> = saved.split("\n\n").filter_map(parse_rule).collect();
        let system = self.dns;
        let left = dns_policy::remove_rules(system)?;
        if !left.is_empty() {
            return Err(io::Error::other(format!(
                "DNS rules remain: {}",
                left.join(", ")
            )));
        }
        for rule in &old {
            system.add_rule(rule)?;
        }
        self.flush_dns()
    }

    fn flush_dns(&self) -> io::Result<()> {
        // A stale cache entry ends by itself.
        let _ = self.dns.flush();
        Ok(())
    }

    fn remove_legacy(&self) -> io::Result<()> {
        let tasks = Tasks::connect()?;
        let name = &self.target.legacy_task;
        if self.legacy(&tasks)?.is_some() {
            tasks.stop(name)?;
            tasks.delete(name)?;
        } else if tasks.find(name)?.is_some() {
            self.info(&format!(
                "The scheduled task \"{name}\" is not from VasleshKon, so it was left alone."
            ));
        }
        Ok(())
    }

    /// A shortcut to the original's batch file would otherwise run that version over this service.
    fn replace_old_scripts(&self) -> io::Result<()> {
        let folder = &self.target.install_dir;
        let batch = read(&self.target.app().join(BATCH))?
            .ok_or_else(|| io::Error::other("VasleshKon.bat is missing in the package."))?;
        let path = folder.join(BATCH);
        if read(&path)?.as_ref() != Some(&batch) {
            write_file(&staged(&path), &batch)?;
            replace(&staged(&path), &path)?;
        }
        for name in PROGRAM_FILES {
            if ![EXE, CONFIG, BATCH].contains(&name) {
                remove_file(&folder.join(name))?;
            }
        }
        Ok(())
    }

    fn change_profiles(&self, what: Profiles) -> io::Result<()> {
        if !self.request.change_profiles {
            return Ok(());
        }
        desktop::change_profiles_as_user(&self.target.program.with_file_name(CLI), what).map(drop)
    }

    fn set_tray(&self) -> io::Result<()> {
        let tasks = Tasks::connect()?;
        let ours = self.tray(&tasks)?.is_some();
        if !ours && tasks.find(TRAY_TASK)?.is_some() {
            return Err(io::Error::other(format!(
                "The scheduled task \"{TRAY_TASK}\" is not from VasleshKon."
            )));
        }
        if !self.request.config.tray {
            return if ours {
                tasks.stop(TRAY_TASK)?;
                tasks.delete(TRAY_TASK)
            } else {
                Ok(())
            };
        }
        let xml = tray_xml(&self.request.user, &self.target.exe());
        tasks.register(TRAY_TASK, &xml)?;
        tasks.start(TRAY_TASK)
    }

    // Changes without a journal

    /// Whether the installation is ours and whole enough to start or stop it.
    fn may_change(&mut self) -> Result<Facts, Trouble> {
        registration::settle(&self.target.service);
        let facts = self.target.observer().observe();
        if evaluate(&facts).setup_unfinished {
            self.bad("The last setup did not finish. Click Repair to put everything in order.");
            return Err(Trouble::SetupOpen);
        }
        // Like removing, this accepts a service with another account.
        match check_owner(Kind::Remove, &facts, self.is_redirected()) {
            Ok(()) => Ok(facts),
            Err(refusal) => Err(self.refuse(refusal)),
        }
    }

    fn refuse(&mut self, refusal: Refusal) -> Trouble {
        self.report(&Outcome::Refused(refusal), Kind::Install);
        Trouble::Refused(refusal)
    }

    fn start(&mut self) -> Result<(), Trouble> {
        self.ui.heading("Starting");
        let facts = self.may_change()?;
        if let Event::Refused(refusal) = self.preflight(Operation::Start) {
            return Err(self.refuse(refusal));
        }
        if !matches!(
            evaluate(&facts).startup,
            Startup::Automatic | Startup::Manual
        ) {
            self.bad("Windows service missing or misconfigured. Click Install or Repair.");
            return Err(Trouble::NotStarted);
        }
        if let Err(e) = registration::start(&self.target.service) {
            self.bad(&format!("Could not start the proxy: {}", reason(&e)));
            return Err(Trouble::NotStarted);
        }
        self.confirm_ready().map_err(|e| {
            self.bad(&format!("Could not start the proxy: {}", reason(&e)));
            if e.kind() == ErrorKind::AddrInUse {
                return Trouble::PortTaken;
            }
            self.name_security_software();
            Trouble::NotStarted
        })
    }

    fn stop(&mut self) -> Result<(), Trouble> {
        self.ui.heading("Stopping");
        let facts = self.may_change()?;
        if let Err(e) = Tasks::connect().and_then(|tasks| self.stop_proxy(&tasks)) {
            self.bad(&format!("Could not stop the proxy: {}", reason(&e)));
            return Err(Trouble::NotStopped);
        }
        self.ui.line(&Line::Ok("Proxy stopped.".into()));
        let routes = evaluate(&facts).routes;
        if routes.hosts || routes.dns_rule {
            self.info(
                "Discord, Roblox and Wattpad cannot connect while the proxy is stopped. Click \
                 Start.",
            );
        }
        Ok(())
    }

    fn set_system_dns(&self, cloudflare: bool) -> Result<(), Trouble> {
        self.ui.heading("Cloudflare DNS");
        let system = self.dns;
        let backup = self.target.system_dns_backup();
        if !cloudflare {
            return match dns_policy::restore(system, &backup) {
                Ok(()) => {
                    let text = "Restored automatic system DNS (DHCP).";
                    self.ui.line(&Line::Ok(text.into()));
                    Ok(())
                }
                Err(left) => Err(self.dns_not_restored(&left)),
            };
        }
        let result = self
            .target
            .prepare_storage()
            .and_then(|_| dns_policy::set_cloudflare(system, &backup));
        match result {
            Ok(Cloudflare::Set { doh, failed }) => {
                for adapter in failed {
                    self.info(&format!("Could not update DNS for {adapter}"));
                }
                let doh = if doh { " with encrypted DoH" } else { "" };
                self.ui.line(&Line::Ok(format!(
                    "System DNS set to Cloudflare (1.1.1.1 / 1.0.0.1{doh})."
                )));
                Ok(())
            }
            Ok(Cloudflare::NoAdapter) => {
                self.info("No active network adapter found. System DNS left unchanged.");
                Err(Trouble::DnsUnchanged)
            }
            Ok(Cloudflare::NotAnswering { unrestored }) if unrestored.is_empty() => {
                self.info(
                    "Cloudflare did not respond. Restored your previous DNS settings to keep you \
                     online.",
                );
                Err(Trouble::DnsUnchanged)
            }
            Ok(Cloudflare::NotAnswering { unrestored }) => Err(self.dns_not_restored(&unrestored)),
            Err(e) => {
                self.bad(&format!("System DNS left unchanged: {}", reason(&e)));
                Err(Trouble::DnsUnchanged)
            }
        }
    }

    fn dns_not_restored(&self, left: &[String]) -> Trouble {
        self.bad(&format!(
            "Could not restore your previous DNS settings: {}",
            left.join(", ")
        ));
        Trouble::DnsNotRestored
    }

    // The end

    fn report(&mut self, outcome: &Outcome, kind: Kind) {
        let why = self.last_error.take().unwrap_or_default();
        match outcome {
            Outcome::Done { warnings } => {
                for step in warnings {
                    self.info(&match step {
                        Step::SetTray => format!(
                            "The service is running, but the tray icon failed to start. Click \
                             Repair to try again. {why}"
                        ),
                        Step::InstallApp => format!(
                            "The service is running, but the app was not copied to Program Files. \
                             Click Repair to try again. {why}"
                        ),
                        Step::SetProfiles => format!(
                            "The service is running, but Discord was not connected to it. Open VasleshKon and click Repair. {why}"
                        ),
                        step => format!("Not completed: {}. {why}", step.name()),
                    });
                }
                self.ui.line(&Line::Ok(match kind {
                    Kind::Install => "Installation complete.".into(),
                    Kind::Remove => {
                        "Removed hosts entries. VasleshKon is fully uninstalled.".into()
                    }
                }));
            }
            Outcome::Refused(refusal) => match refusal {
                // The preflight has already said why.
                Refusal::Preflight(_) | Refusal::Cancelled => {}
                Refusal::ForeignService => {
                    self.bad("Another Windows service already uses this name.");
                }
                Refusal::WrongAccount => {
                    self.bad("Setup stopped because the service account is not LocalService.");
                }
                Refusal::Redirected => {
                    self.bad("Cannot use a redirected installation directory.");
                }
                Refusal::Unreadable => {
                    self.bad(&format!("Some system details could not be read. {why}"));
                }
                Refusal::NoJournal => {
                    self.bad(&format!("The setup journal could not be written. {why}"));
                }
            },
            Outcome::RolledBack(cause) => {
                match cause {
                    Cause::Failed(Step::StopOwner) => {
                        self.bad(&format!("Setup failed: The service did not stop. {why}"));
                        self.info("Restart the PC and click Repair.");
                    }
                    Cause::Failed(_) => self.bad(&format!("Setup failed: {why}")),
                    Cause::Cancelled => self.info("Setup was cancelled."),
                    Cause::Interrupted => {}
                }
                self.info(
                    "Your previous setup was restored. Programs that were stopped for the setup \
                     stay stopped.",
                );
            }
            Outcome::Unfinished(step) => {
                self.bad(&format!("Setup could not finish: {}. {why}", step.name()));
                self.info("Click Repair to put everything in order.");
            }
        }
    }
}

// Files

fn unreadable(what: &str) -> io::Error {
    io::Error::other(format!("Could not read: {what}."))
}

fn operation_name() -> String {
    format!("setup-{:016x}", random())
}

/// Different every time. Nothing secret depends on it.
pub(crate) fn random() -> u64 {
    RandomState::new().build_hasher().finish()
}

pub(crate) fn read(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn exists(path: &Path) -> io::Result<bool> {
    path.try_exists()
}

/// Where a file waits before it is moved into place.
pub(crate) fn staged(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".new");
    name.into()
}

/// Returns once the bytes are on the disk.
pub(crate) fn write_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

fn append(path: &Path, text: &str) -> io::Result<()> {
    let mut file = OpenOptions::new().append(true).open(path)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()
}

pub(crate) fn remove_file(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Empties a file, which a service that writes it allows. The service account may write in the
/// folder of the log, so a link there is opened as itself and refused, never followed with these
/// rights.
pub fn empty_file(path: &Path) -> io::Result<()> {
    let opened = OpenOptions::new()
        .write(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path);
    let file = match opened {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        opened => opened?,
    };
    if file.metadata()?.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(io::Error::other(
            "The log is a link. Delete it and try again.",
        ));
    }
    file.set_len(0)
}

fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}

/// Moves a file over another one in a single step and waits for the disk. Virus scanners hold a
/// new program for a moment, so it tries again.
pub(crate) fn replace(from: &Path, to: &Path) -> io::Result<()> {
    let (from, to) = (wide(from), wide(to));
    let flags = MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH;
    let start = Instant::now();
    loop {
        // SAFETY: both paths are null-terminated.
        if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), flags) } != 0 {
            return Ok(());
        }
        let error = io::Error::last_os_error();
        let is_held = matches!(
            error.raw_os_error().map(|code| code as u32),
            Some(ERROR_SHARING_VIOLATION | ERROR_ACCESS_DENIED)
        );
        if !is_held || start.elapsed() > HELD_WAIT {
            return Err(error);
        }
        thread::sleep(HELD_PAUSE);
    }
}

/// Asks Windows to delete a file or an empty folder when it starts the next time.
fn delete_at_restart(path: &Path) -> io::Result<()> {
    let path = wide(path);
    // SAFETY: the path is null-terminated, and no new name means deleting.
    match unsafe { MoveFileExW(path.as_ptr(), null(), MOVEFILE_DELAY_UNTIL_REBOOT) } {
        0 => Err(io::Error::last_os_error()),
        _ => Ok(()),
    }
}

/// A security descriptor made from its text form.
struct Descriptor(*mut std::ffi::c_void);

impl Descriptor {
    fn new(text: &str) -> io::Result<Self> {
        let text = wide(text);
        let mut descriptor = null_mut();
        // SAFETY: the text is null-terminated and the output is a valid place.
        let ok = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                text.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                null_mut(),
            )
        };
        if ok == 0 || descriptor.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(descriptor))
    }
}

impl Drop for Descriptor {
    fn drop(&mut self) {
        // SAFETY: this value owns the block, which came from LocalAlloc.
        unsafe { LocalFree(self.0) };
    }
}

/// Creates the folder with this access list, or gives it to an existing one.
fn secure_folder(path: &Path, access: &str) -> io::Result<()> {
    let descriptor = Descriptor::new(access)?;
    let name = wide(path);
    let attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0,
        bInheritHandle: 0,
    };
    // SAFETY: the path is null-terminated and the descriptor outlives the call.
    if unsafe { CreateDirectoryW(name.as_ptr(), &attributes) } != 0 {
        return Ok(());
    }
    let error = io::Error::last_os_error();
    if error.kind() != ErrorKind::AlreadyExists {
        return Err(error);
    }
    if !fs::symlink_metadata(path)?.is_dir() {
        return Err(io::Error::other(format!(
            "{} is not a folder.",
            path.display()
        )));
    }
    let (mut dacl, mut owner): (*mut ACL, PSID) = (null_mut(), null_mut());
    let (mut present, mut defaulted) = (0, 0);
    // SAFETY: the descriptor is valid, the outputs point into it and are used while it lives.
    let result = unsafe {
        if GetSecurityDescriptorDacl(descriptor.0, &mut present, &mut dacl, &mut defaulted) == 0
            || GetSecurityDescriptorOwner(descriptor.0, &mut owner, &mut defaulted) == 0
        {
            return Err(io::Error::last_os_error());
        }
        // A missing list would mean access for everyone.
        if present == 0 || dacl.is_null() || owner.is_null() {
            return Err(io::Error::other("The access list is empty."));
        }
        SetNamedSecurityInfoW(
            name.as_ptr(),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION
                | DACL_SECURITY_INFORMATION
                | PROTECTED_DACL_SECURITY_INFORMATION,
            owner,
            null_mut(),
            dacl,
            null_mut(),
        )
    };
    match result {
        0 => Ok(()),
        code => Err(io::Error::from_raw_os_error(code as i32)),
    }
}

/// One rule as lines, ended by an empty one.
fn format_rule(rule: &Rule) -> String {
    format!(
        "{}\n{}\n{}\n{}\n\n",
        rule.comment,
        rule.display_name,
        rule.namespaces.join(" "),
        rule.servers.join(" ")
    )
}

fn parse_rule(text: &str) -> Option<Rule> {
    let mut lines = text.lines();
    let words = |line: &str| line.split_whitespace().map(str::to_owned).collect();
    Some(Rule {
        name: String::new(),
        comment: lines.next()?.to_owned(),
        display_name: lines.next()?.to_owned(),
        namespaces: words(lines.next()?),
        servers: words(lines.next()?),
    })
}

fn local_dns_answers(host: &str) -> bool {
    let ask = || -> io::Result<bool> {
        let query = build_query(host, 1).ok_or(ErrorKind::InvalidInput)?;
        let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))?;
        socket.set_read_timeout(Some(START_PAUSE))?;
        let server = SocketAddrV4::new(dns_policy::RULE_SERVER, 53);
        socket.send_to(&query, server)?;
        let mut reply = [0; 512];
        let (count, from) = socket.recv_from(&mut reply)?;
        Ok(from == SocketAddr::V4(server) && reply[..count].ends_with(&[127, 0, 0, 1]))
    };
    ask().unwrap_or(false)
}

// Processes and users

fn image_path(pid: u32) -> Option<PathBuf> {
    // SAFETY: no pointers are passed.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return None;
    }
    // SAFETY: the handle is valid and has no other owner.
    let process = unsafe { OwnedHandle::from_raw_handle(process) };
    let mut name = vec![0u16; 32 * 1024];
    let mut length = name.len() as u32;
    // SAFETY: the handle is open and `length` is the size of the buffer.
    let ok = unsafe {
        QueryFullProcessImageNameW(process.as_raw_handle(), 0, name.as_mut_ptr(), &mut length)
    };
    (ok != 0).then(|| String::from_utf16_lossy(&name[..length as usize]).into())
}

/// The proxy of a version before the Windows service. An editor with that script does not count.
fn is_legacy_process(process: &Process) -> bool {
    process.name.eq_ignore_ascii_case("powershell")
        && process
            .command_line
            .as_ref()
            .is_ok_and(|line| runs_legacy_script(line))
}

fn same_path(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

/// Reads a structure from the token of a process. `size` has to be exact for a fixed one.
pub(crate) fn token_information(
    process: *mut std::ffi::c_void,
    class: i32,
    size: usize,
) -> io::Result<Vec<u64>> {
    let mut token = null_mut();
    // SAFETY: the process handle is open or the pseudo handle, and `token` is a valid place.
    if unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the token is valid and has no other owner.
    let token = unsafe { OwnedHandle::from_raw_handle(token) };
    let mut buffer = vec![0u64; size.div_ceil(8)];
    // SAFETY: the token is open and the buffer holds at least `size` bytes.
    let ok = unsafe {
        let target = buffer.as_mut_ptr().cast();
        GetTokenInformation(token.as_raw_handle(), class, target, size as u32, &mut 0)
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(buffer)
}

pub fn is_elevated() -> io::Result<bool> {
    // SAFETY: the pseudo handle is always valid.
    let buffer = token_information(
        unsafe { GetCurrentProcess() },
        TokenElevation,
        size_of::<TOKEN_ELEVATION>(),
    )?;
    // SAFETY: a successful query for this class fills this structure.
    Ok(unsafe { (*buffer.as_ptr().cast::<TOKEN_ELEVATION>()).TokenIsElevated } != 0)
}

/// The SID of the user a process runs as.
pub(crate) fn user_of(process: *mut std::ffi::c_void) -> io::Result<String> {
    // The structure and the longest SID fit into this.
    let buffer = token_information(process, TokenUser, 256)?;
    let mut text = null_mut();
    // SAFETY: a successful query fills this structure, whose SID lies in the same buffer. The
    // text is null-terminated and freed after it was copied.
    unsafe {
        let user = &*buffer.as_ptr().cast::<TOKEN_USER>();
        if ConvertSidToStringSidW(user.User.Sid, &mut text) == 0 {
            return Err(io::Error::last_os_error());
        }
        let length = (0..).take_while(|&i| *text.add(i) != 0).count();
        let sid = String::from_utf16_lossy(std::slice::from_raw_parts(text, length));
        LocalFree(text.cast());
        Ok(sid)
    }
}

/// The entry of our service in the Service Control Manager.
mod registration {
    use super::*;

    struct Handle(SC_HANDLE);

    impl Drop for Handle {
        fn drop(&mut self) {
            // SAFETY: this value owns an open handle.
            unsafe { CloseServiceHandle(self.0) };
        }
    }

    fn manager(access: u32) -> io::Result<Handle> {
        // SAFETY: null names select this computer and its active database.
        let handle = unsafe { OpenSCManagerW(null(), null(), access) };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Handle(handle))
    }

    fn open(name: &str, access: u32) -> io::Result<Option<Handle>> {
        let manager = manager(SC_MANAGER_CONNECT)?;
        let name = wide(name);
        // SAFETY: the manager is open and the name null-terminated.
        let handle = unsafe { OpenServiceW(manager.0, name.as_ptr(), access) };
        if !handle.is_null() {
            return Ok(Some(Handle(handle)));
        }
        let error = io::Error::last_os_error();
        match error.raw_os_error() {
            Some(code) if code == ERROR_SERVICE_DOES_NOT_EXIST as i32 => Ok(None),
            _ => Err(error),
        }
    }

    fn done(result: i32) -> io::Result<()> {
        match result {
            0 => Err(io::Error::last_os_error()),
            _ => Ok(()),
        }
    }

    pub fn create(name: &str, exe: &Path, manual: bool) -> io::Result<()> {
        let start = if manual {
            SERVICE_DEMAND_START
        } else {
            SERVICE_AUTO_START
        };
        let access = SERVICE_CHANGE_CONFIG | SERVICE_START;
        let service = match open(name, access)? {
            Some(service) => service,
            None => {
                let manager = manager(SC_MANAGER_CONNECT | SC_MANAGER_CREATE_SERVICE)?;
                let path = wide(format!("\"{}\"", exe.display()));
                let (name, display) = (wide(name), wide(DISPLAY_NAME));
                let account = wide(ACCOUNT);
                // SAFETY: the manager is open and all texts are null-terminated. Null pointers
                // mean no group, tag, dependencies or password.
                let handle = unsafe {
                    CreateServiceW(
                        manager.0,
                        name.as_ptr(),
                        display.as_ptr(),
                        access,
                        SERVICE_WIN32_OWN_PROCESS,
                        start,
                        SERVICE_ERROR_NORMAL,
                        path.as_ptr(),
                        null(),
                        null_mut(),
                        null(),
                        account.as_ptr(),
                        null(),
                    )
                };
                if handle.is_null() {
                    return Err(io::Error::last_os_error());
                }
                Handle(handle)
            }
        };
        set_start_type(&service, start)?;
        let restarts = RECOVERY.map(|delay| (SC_ACTION_RESTART, delay));
        set_recovery(&service, RECOVERY_RESET, &restarts)
    }

    fn set_start_type(service: &Handle, start: SERVICE_START_TYPE) -> io::Result<()> {
        let keep = SERVICE_NO_CHANGE;
        // SAFETY: the service is open. Null pointers and the constant leave a value as it is.
        done(unsafe {
            ChangeServiceConfigW(
                service.0,
                keep,
                start,
                keep,
                null(),
                null(),
                null_mut(),
                null(),
                null(),
                null(),
                null(),
            )
        })
    }

    fn set_recovery(
        service: &Handle,
        reset: u32,
        actions: &[(SC_ACTION_TYPE, u32)],
    ) -> io::Result<()> {
        let mut list: Vec<SC_ACTION> = actions
            .iter()
            .map(|&(kind, delay)| SC_ACTION {
                Type: kind,
                Delay: delay,
            })
            .collect();
        let recovery = SERVICE_FAILURE_ACTIONSW {
            dwResetPeriod: reset,
            lpRebootMsg: null_mut(),
            lpCommand: null_mut(),
            cActions: list.len() as u32,
            // A pointer with a count of zero removes all actions.
            lpsaActions: list.as_mut_ptr(),
        };
        let info = (&raw const recovery).cast();
        // SAFETY: the service is open, and the structure and its list outlive the call.
        done(unsafe { ChangeServiceConfig2W(service.0, SERVICE_CONFIG_FAILURE_ACTIONS, info) })
    }

    /// The start type and recovery actions as text. `None` without a service.
    pub fn save(name: &str) -> io::Result<Option<Vec<u8>>> {
        let Some(service) = open(name, SERVICE_QUERY_CONFIG)? else {
            return Ok(None);
        };
        // Both calls accept at most 8 KiB.
        let mut buffer = [0u64; 1024];
        let size = size_of_val(&buffer) as u32;
        // SAFETY: the service is open and `size` is the size of the aligned buffer. After a
        // successful call it starts with the structure, whose list lies in the same buffer.
        unsafe {
            let target = buffer.as_mut_ptr();
            done(QueryServiceConfigW(service.0, target.cast(), size, &mut 0))?;
            let start = (*target.cast::<QUERY_SERVICE_CONFIGW>()).dwStartType;
            let level = SERVICE_CONFIG_FAILURE_ACTIONS;
            done(QueryServiceConfig2W(
                service.0,
                level,
                target.cast(),
                size,
                &mut 0,
            ))?;
            let recovery = &*target.cast::<SERVICE_FAILURE_ACTIONSW>();
            let mut text = format!("{start} {}", recovery.dwResetPeriod);
            if !recovery.lpsaActions.is_null() {
                let count = recovery.cActions as usize;
                for action in std::slice::from_raw_parts(recovery.lpsaActions, count) {
                    text += &format!(" {}:{}", action.Type, action.Delay);
                }
            }
            Ok(Some(text.into_bytes()))
        }
    }

    pub fn restore(name: &str, saved: &[u8]) -> io::Result<()> {
        let damaged = || unreadable("backup of the service");
        let text = std::str::from_utf8(saved).map_err(|_| damaged())?;
        let mut words = text.split(' ');
        let mut number = || words.next()?.parse::<u32>().ok();
        let (start, reset) = number().zip(number()).ok_or_else(damaged)?;
        let actions: Option<Vec<_>> = words
            .map(|word| {
                let (kind, delay) = word.split_once(':')?;
                Some((kind.parse().ok()?, delay.parse().ok()?))
            })
            .collect();
        // Changing to a restart action needs the right to start.
        let access = SERVICE_CHANGE_CONFIG | SERVICE_START;
        let service = open(name, access)?.ok_or(ErrorKind::NotFound)?;
        set_start_type(&service, start)?;
        set_recovery(&service, reset, &actions.ok_or_else(damaged)?)
    }

    pub fn start(name: &str) -> io::Result<()> {
        let service = open(name, SERVICE_START)?.ok_or(ErrorKind::NotFound)?;
        // SAFETY: the service is open and gets no arguments.
        let result = done(unsafe { StartServiceW(service.0, 0, null()) });
        match result {
            Err(e) if e.raw_os_error() == Some(ERROR_SERVICE_ALREADY_RUNNING as i32) => Ok(()),
            result => result,
        }
    }

    /// Waits while the service is starting or stopping. Whoever goes on finds out the rest.
    pub fn settle(name: &str) {
        let Ok(Some(service)) = open(name, SERVICE_QUERY_STATUS) else {
            return;
        };
        settle_with(|| {
            // SAFETY: the structure is plain data, the service is open and the pointer valid.
            unsafe {
                let mut status: SERVICE_STATUS = std::mem::zeroed();
                let known = QueryServiceStatus(service.0, &mut status) != 0;
                known.then_some(status.dwCurrentState)
            }
        });
    }

    pub fn settle_with(mut state: impl FnMut() -> Option<SERVICE_STATUS_CURRENT_STATE>) {
        let start = Instant::now();
        while let Some(SERVICE_START_PENDING | SERVICE_STOP_PENDING) = state()
            && start.elapsed() < SETTLE_WAIT
        {
            thread::sleep(EXIT_PAUSE);
        }
    }

    pub fn delete(name: &str) -> io::Result<()> {
        const DELETE: u32 = 0x0001_0000;
        let Some(service) = open(name, DELETE)? else {
            return Ok(());
        };
        // SAFETY: the service is open.
        match done(unsafe { DeleteService(service.0) }) {
            Err(e) if e.raw_os_error() == Some(ERROR_SERVICE_MARKED_FOR_DELETE as i32) => Ok(()),
            result => result,
        }
    }
}

/// Nothing here can reach the real installation: `Target::real` refuses a test program, and every
/// other target points into the build folder and at names that do not exist.
#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use vk_core::wmi::WmiError;

    use super::*;

    #[derive(Default)]
    struct Recorder(RefCell<Vec<String>>);

    impl Ui for Recorder {
        fn heading(&self, text: &str) {
            self.0.borrow_mut().push(format!("# {text}"));
        }
        fn line(&self, line: &Line) {
            self.0.borrow_mut().push(format!("{line:?}"));
        }
        fn ask_conflicts(&self, _: Vec<String>) -> Reply {
            Reply::Cancel
        }
        fn ask_port(&self, _: &PortOwner) -> Reply {
            Reply::Port(false)
        }
        fn is_cancelled(&self) -> bool {
            false
        }
    }

    fn isolated(name: &str) -> (Target, Request) {
        let program = std::env::current_exe().unwrap();
        let root = program.with_file_name(format!("setup-{name}"));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join(r"System32\drivers\etc")).unwrap();
        fs::create_dir_all(root.join(r"App\Setup\Backup")).unwrap();
        let new = root.join("new.exe");
        fs::write(&new, "new program").unwrap();
        let target = Target {
            install_dir: root.join("App"),
            system_root: root,
            service: "VasleshKonSetupTestMissing".into(),
            legacy_task: "VasleshKon setup test missing".into(),
            program: new,
        };
        let request = Request {
            kind: Kind::Remove,
            config: ServiceConfig::default(),
            flags: Flags::default(),
            user: "S-1-5-19".into(),
            installed: "2026-12-28 14:00".into(),
            change_profiles: false,
        };
        (target, request)
    }

    fn with_carrier(name: &str, test: impl FnOnce(&mut Carrier)) {
        let (target, request) = isolated(name);
        let ui = Recorder::default();
        test(&mut Carrier {
            target,
            request,
            ui: &ui,
            dns: &dns_policy::Windows,
            last_error: None,
        });
    }

    #[test]
    fn a_test_program_never_gets_the_real_target() {
        let refused = Target::real().err().unwrap();
        assert_eq!(refused.kind(), ErrorKind::PermissionDenied);
        assert!(refused.to_string().starts_with("Only a VasleshKon program"));

        for program in ["setup-test.exe", "vk_windows-1a2b.exe", "cargo.exe", ""] {
            assert!(!is_product(program), "{program}");
        }
        for program in ["vasleshkon-service.exe", "VasleshKon-CLI.exe"] {
            assert!(is_product(program), "{program}");
        }
        assert!(may_touch_the_machine(true, true).is_ok());
        for (known, elevated) in [(true, false), (false, true), (false, false)] {
            assert!(may_touch_the_machine(known, elevated).is_err());
        }
    }

    #[cfg(feature = "sandbox-test")]
    #[test]
    fn the_fault_test_counts_only_in_the_sandbox() {
        assert!(is_fault_test("setup-test.exe", true));
        assert!(!is_fault_test("setup-test.exe", false));
        assert!(!is_fault_test("cargo.exe", true));
        assert!(!in_sandbox());
    }

    #[test]
    fn only_a_powershell_that_runs_the_old_script_is_ended() {
        let process = |name: &str, line: &str| Process {
            name: name.into(),
            pid: 1,
            command_line: Ok(line.into()),
        };
        let line = r#"powershell.exe -NoProfile -File "D:\VasleshKon-proxy.ps1" -Mode auto"#;
        assert!(is_legacy_process(&process("PowerShell", line)));
        assert!(!is_legacy_process(&process("notepad", line)));
        let editing = r#"powershell.exe -Command "ise D:\VasleshKon-proxy.ps1""#;
        assert!(!is_legacy_process(&process("powershell", editing)));
        let unknown = Process {
            command_line: Err(Unreadable),
            ..process("powershell", "")
        };
        assert!(!is_legacy_process(&unknown));
    }

    #[test]
    fn a_file_that_is_held_for_a_moment_is_still_replaced() {
        with_carrier("held", |setup| {
            let path = setup.target.exe();
            fs::write(&path, "old").unwrap();
            fs::write(staged(&path), "new").unwrap();
            let held = OpenOptions::new()
                .read(true)
                .share_mode(0)
                .open(&path)
                .unwrap();
            let scanner = thread::spawn(move || {
                thread::sleep(HELD_PAUSE * 4);
                drop(held);
            });
            replace(&staged(&path), &path).unwrap();
            scanner.join().unwrap();
            assert_eq!(fs::read(&path).unwrap(), b"new");
        });
    }

    #[test]
    fn our_dns_backup_comes_before_the_one_of_the_original() {
        with_carrier("dns-backup", |setup| {
            let ours = setup.target.setup_dir().join(DNS_BACKUP);
            let originals = setup.target.install_dir.join(DNS_BACKUP);
            assert_eq!(setup.target.system_dns_backup(), ours);
            fs::write(&originals, "[]").unwrap();
            assert_eq!(setup.target.system_dns_backup(), originals);
            fs::write(&ours, "[]").unwrap();
            assert_eq!(setup.target.system_dns_backup(), ours);
        });
    }

    #[test]
    fn storage_goes_only_when_nothing_needs_it() {
        with_carrier("tidy", |setup| {
            let target = &setup.target;
            let (folder, ledger) = (target.setup_dir(), target.setup_dir().join(LEDGER));
            fs::remove_dir(folder.join("Backup")).unwrap();
            fs::write(&ledger, "").unwrap();
            for needed in [target.exe(), journal_path(target)] {
                fs::write(&needed, "").unwrap();
                target.tidy();
                assert!(ledger.exists(), "{}", needed.display());
                fs::remove_file(needed).unwrap();
            }
            // The user's log and a DNS backup that could not be restored.
            let kept = folder.join(DNS_BACKUP);
            fs::write(&kept, "[]").unwrap();
            fs::create_dir(target.install_dir.join("Data")).unwrap();
            target.tidy();
            assert!(!ledger.exists() && kept.exists());
            fs::remove_file(&kept).unwrap();
            target.tidy();
            assert!(!folder.exists() && target.install_dir.join("Data").exists());
            fs::remove_dir(target.install_dir.join("Data")).unwrap();
            target.tidy();
            assert!(!target.install_dir.exists());
        });
    }

    /// Refused before anything is touched.
    #[test]
    fn a_change_is_refused_while_a_setup_is_open() {
        let run = |name: &str, journal: &str, change: Change| {
            let (target, _) = isolated(name);
            fs::write(journal_path(&target), journal).unwrap();
            let ui = Recorder::default();
            let result = super::change(target, change, &ui);
            (result.unwrap_err(), ui.0.into_inner().join("; "))
        };
        // Damaged counts as open, because only a repair may decide.
        for change in [Change::Start(Flags::default()), Change::Stop] {
            let (trouble, said) = run("change-open", "nonsense;", change);
            assert_eq!(trouble, Trouble::SetupOpen);
            assert!(said.contains("The last setup did not finish."), "{said}");
        }
        assert_eq!(Trouble::Refused(Refusal::Preflight(4)).exit_code(), 4);
        assert_eq!(Trouble::NotStarted.exit_code(), 7);
    }

    #[test]
    fn an_end_right_after_closing_the_journal_is_cleaned_up_later() {
        let committed = "\ncommitted;\nclosed;";
        for (kind, rest, is_forgotten) in [
            ("install", committed, false),
            ("remove", committed, true),
            // Rolled back, so it is installed as before.
            ("remove", "\nundoing;\nclosed;", false),
        ] {
            with_carrier("closed", |setup| {
                let begin = format!("begin op-1 {kind} service=running legacy=absent tray=absent");
                let text =
                    format!("vasleshkon-journal 1;\n{begin} program=present config=present;{rest}");
                let journal = setup.journal();
                fs::write(&journal, text).unwrap();
                fs::write(setup.backup("hosts"), "127.0.0.1 localhost").unwrap();
                fs::write(staged(&setup.target.exe()), "new").unwrap();
                for _ in 0..2 {
                    let outcome = setup.resume(&mut |_, _| panic!("nothing is left to do"));
                    assert_eq!(outcome.unwrap(), None);
                    assert!(!setup.target.setup_dir().join("Backup").exists());
                    assert!(!staged(&setup.target.exe()).exists());
                    assert_eq!(journal.exists(), !is_forgotten, "{kind}{rest}");
                    assert_eq!(setup.target.install_dir.exists(), !is_forgotten);
                }
            });
        }
    }

    #[test]
    fn old_scripts_give_way_to_the_new_batch_file() {
        with_carrier("scripts", |setup| {
            let folder = setup.target.install_dir.clone();
            let foreign = "my-notes.ps1";
            for name in PROGRAM_FILES.into_iter().chain([foreign]) {
                fs::write(folder.join(name), "old").unwrap();
            }
            let left = || {
                let mut names: Vec<_> = fs::read_dir(&folder)
                    .unwrap()
                    .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                    .filter(|name| name.contains('.'))
                    .collect();
                names.sort();
                names
            };
            // Without a new one, the old ones stay together.
            fs::create_dir(setup.target.app()).unwrap();
            assert!(setup.replace_old_scripts().is_err());
            assert_eq!(left().len(), PROGRAM_FILES.len() + 1);

            fs::write(setup.target.app().join(BATCH), "new").unwrap();
            for _ in 0..2 {
                setup.replace_old_scripts().unwrap();
                assert_eq!(left(), [EXE, BATCH, foreign, CONFIG]);
                assert_eq!(fs::read(folder.join(BATCH)).unwrap(), b"new");
                assert_eq!(fs::read(folder.join(EXE)).unwrap(), b"old");
            }
            setup.apply(Step::DeleteFiles).unwrap();
            assert_eq!(left(), [foreign]);
        });
    }

    #[test]
    fn a_note_about_a_failed_setup_does_not_keep_the_app_folder() {
        with_carrier("note", |setup| {
            let app = setup.target.app();
            fs::create_dir(&app).unwrap();
            fs::write(app.join("VasleshKon-setup.txt"), "failed").unwrap();
            for _ in 0..2 {
                setup.apply(Step::DeleteFiles).unwrap();
                assert!(!app.exists());
            }
        });
    }

    #[test]
    fn a_window_whose_files_were_removed_gets_a_clear_answer() {
        with_carrier("no-package", |setup| {
            fs::remove_file(&setup.target.program).unwrap();
            let error = setup.apply(Step::ReplaceProgram).unwrap_err();
            assert!(
                error
                    .to_string()
                    .starts_with("The program files are missing.")
            );
        });
    }

    /// The protected folder needs an administrator, so without one nothing is even created.
    #[test]
    fn without_administrator_rights_nothing_changes() {
        if is_elevated().unwrap() {
            return;
        }
        let (target, request) = isolated("no-rights");
        let folder = target.install_dir.clone();
        fs::remove_dir_all(&folder).unwrap();
        let hosts = target.hosts();
        fs::write(&hosts, "127.0.0.1 localhost\r\n").unwrap();
        let ui = Recorder::default();
        let mut actions = Vec::new();
        let outcome = carry_out(target, request, &ui, &mut |moment, action| {
            if matches!(moment, Moment::Before) {
                actions.push(action.clone());
            }
        });
        let refused = Outcome::Refused(Refusal::NoJournal);
        assert_eq!(outcome.unwrap(), refused);
        assert!(!actions.iter().any(|action| matches!(action, Action::Do(_))));
        assert_eq!(fs::read(&hosts).unwrap(), b"127.0.0.1 localhost\r\n");
        assert!(!folder.exists());
    }

    #[test]
    fn a_file_is_replaced_once_and_can_be_put_back_twice() {
        with_carrier("files", |setup| {
            let path = setup.target.exe();
            fs::write(&path, "old program").unwrap();
            fs::write(setup.backup(EXE), "old program").unwrap();
            // Without an intact staged file the old one stays.
            fs::write(staged(&path), "new prog").unwrap();
            assert!(setup.put(EXE, b"new program").is_err());
            assert_eq!(fs::read(&path).unwrap(), b"old program");

            fs::write(staged(&path), "new program").unwrap();
            for _ in 0..2 {
                setup.put(EXE, b"new program").unwrap();
                assert_eq!(fs::read(&path).unwrap(), b"new program");
                assert!(!staged(&path).exists());
            }
            for _ in 0..2 {
                setup.put_back(EXE, true).unwrap();
                assert_eq!(fs::read(&path).unwrap(), b"old program");
            }
            // A backup that is gone must not look like "there was no program".
            fs::remove_file(setup.backup(EXE)).unwrap();
            assert!(setup.put_back(EXE, true).is_err());
            assert!(path.exists());
            for _ in 0..2 {
                setup.put_back(EXE, false).unwrap();
                assert!(!path.exists());
            }
        });
    }

    #[test]
    fn hosts_come_back_exactly_unless_someone_edited_them() {
        with_carrier("hosts", |setup| {
            let path = setup.target.hosts();
            let services = [Service::Discord];
            let plain = b"127.0.0.1 localhost\r\n".to_vec();
            let old = hosts::apply(&plain, &services, "2026-01-01 10:00").unwrap();
            fs::write(&path, &old.bytes).unwrap();
            fs::write(setup.backup("hosts"), &old.bytes).unwrap();

            setup.request.config.services = vec![Service::Roblox];
            setup.route_hosts().unwrap();
            let new = fs::read(&path).unwrap();
            assert_ne!(new, old.bytes);
            for _ in 0..2 {
                setup.restore_hosts_file().unwrap();
                assert_eq!(fs::read(&path).unwrap(), old.bytes);
            }

            // A line that was added after us stays, and our earlier block comes back.
            let edited = [&new[..], b"10.0.0.1 printer\r\n"].concat();
            fs::write(&path, &edited).unwrap();
            setup.restore_hosts_file().unwrap();
            let text = String::from_utf8(fs::read(&path).unwrap()).unwrap();
            assert!(text.contains("10.0.0.1 printer"), "{text}");
            assert!(text.contains("# Services: Discord\r\n"), "{text}");
            assert!(text.contains("# Installed: 2026-01-01 10:00"), "{text}");
            assert!(!text.contains("roblox"), "{text}");
        });
    }

    #[test]
    fn a_foreign_edit_survives_when_there_was_no_block_before() {
        with_carrier("hosts-fresh", |setup| {
            let path = setup.target.hosts();
            fs::write(&path, "127.0.0.1 localhost\r\n").unwrap();
            fs::write(setup.backup("hosts"), "127.0.0.1 localhost\r\n").unwrap();
            setup.route_hosts().unwrap();
            let mut edited = fs::read(&path).unwrap();
            edited.extend_from_slice(b"10.0.0.1 printer\r\n");
            fs::write(&path, edited).unwrap();
            setup.restore_hosts_file().unwrap();
            let text = String::from_utf8(fs::read(&path).unwrap()).unwrap();
            assert!(
                text.contains("10.0.0.1 printer") && !text.contains("discord"),
                "{text}"
            );
        });
    }

    #[test]
    fn a_dns_rule_survives_the_backup() {
        let rule = dns_policy::rule_for(&[Service::Discord, Service::Wattpad]);
        let text = format!("{}{}", format_rule(&rule), format_rule(&rule));
        let back: Vec<_> = text.split("\n\n").filter_map(parse_rule).collect();
        assert_eq!(back, [rule.clone(), rule]);
        assert_eq!("".split("\n\n").filter_map(parse_rule).count(), 0);
    }

    /// A Windows whose WMI has no class for DNS rules, as in the reports of 0x80041002.
    struct NoProvider;

    impl System for NoProvider {
        fn rules(&self) -> io::Result<Vec<Rule>> {
            Err(io::Error::other(WmiError {
                code: 0x8004_1002,
                ..WmiError::default()
            }))
        }
        fn has_stored_rule(&self) -> io::Result<bool> {
            Ok(false)
        }
        fn add_rule(&self, _: &Rule) -> io::Result<()> {
            self.rules().map(drop)
        }
        fn remove_rule(&self, _: &str) -> io::Result<()> {
            self.rules().map(drop)
        }
        fn adapters(&self) -> io::Result<Vec<dns_policy::Adapter>> {
            Ok(Vec::new())
        }
        fn set_servers(&self, _: &str, _: bool, _: &[std::net::IpAddr]) -> io::Result<()> {
            Ok(())
        }
        fn register_doh(&self, _: std::net::IpAddr, _: &str) -> io::Result<()> {
            Ok(())
        }
        fn flush(&self) -> io::Result<()> {
            Ok(())
        }
        fn resolve(&self, _: &str) -> Vec<std::net::IpAddr> {
            Vec::new()
        }
        fn pause(&self) {}
    }

    /// Setup works with hosts entries alone, so a PC without DNS rules must get past the backup,
    /// back again, and through an uninstall.
    #[test]
    fn a_pc_without_dns_rules_can_install_undo_and_remove() {
        with_carrier("no-provider", |setup| {
            setup.dns = &NoProvider;
            setup.apply(Step::BackUp).unwrap();
            for _ in 0..2 {
                setup.restore_rules().unwrap();
                setup.apply(Step::DetachDns).unwrap();
            }
        });
    }

    /// The failed route keeps its reason, for the case that the hosts file fails as well.
    #[test]
    fn a_dns_rule_that_cannot_be_made_keeps_its_code() {
        with_carrier("no-route", |setup| {
            setup.dns = &NoProvider;
            let error = setup.apply(Step::RouteDns).unwrap_err();
            assert_eq!(dns_policy::wmi_cause(&error).unwrap().code, 0x8004_1002);
        });
    }

    #[test]
    fn links_are_recognized_and_plain_folders_are_not() {
        with_carrier("links", |setup| {
            assert_eq!(setup.is_redirected(), Ok(false));
        });
        // Every Windows profile has this link, which only its owner may follow.
        let link = Path::new(r"C:\Documents and Settings");
        let attributes = fs::symlink_metadata(link).unwrap().file_attributes();
        assert_ne!(attributes & FILE_ATTRIBUTE_REPARSE_POINT, 0);
    }

    /// Reads the settings of a Windows service and the current user. Changes neither.
    #[test]
    fn service_settings_and_users_can_be_read() {
        for name in ["VasleshKonSetupTestMissing", "Dnscache"] {
            let start = Instant::now();
            registration::settle(name);
            assert!(start.elapsed() < Duration::from_secs(5), "{name}");
        }
        let missing = registration::save("VasleshKonSetupTestMissing").unwrap();
        assert_eq!(missing, None);
        let saved = registration::save("Dnscache").unwrap().unwrap();
        let text = String::from_utf8(saved).unwrap();
        assert!(text.starts_with("2 "), "{text}");

        // SAFETY: the pseudo handle is always valid.
        let own = user_of(unsafe { GetCurrentProcess() }).unwrap();
        assert!(own.starts_with("S-1-5-21-"), "{own}");
        let own_path = image_path(std::process::id()).unwrap();
        assert!(same_path(&own_path, &std::env::current_exe().unwrap()));
    }

    #[test]
    fn a_starting_service_is_waited_for_and_any_other_is_not() {
        let pending = [SERVICE_START_PENDING, SERVICE_STOP_PENDING];
        for end in [Some(SERVICE_RUNNING), Some(SERVICE_STOPPED), None] {
            let mut states = pending.map(Some).into_iter().chain([end]);
            registration::settle_with(|| states.next().expect("asked once too often"));
            assert!(states.next().is_none());
        }
    }

    #[test]
    fn every_access_list_is_valid_and_keeps_users_out() {
        for text in [FOLDER_ACCESS, DATA_ACCESS, SETUP_ACCESS] {
            Descriptor::new(text).unwrap();
            assert!(text.starts_with("O:BAD:P("), "not protected: {text}");
            assert!(text.contains("0x1200a9;;;BU") && !text.contains("WD"));
        }
        assert!(!SETUP_ACCESS.contains("LS"));
    }
}
