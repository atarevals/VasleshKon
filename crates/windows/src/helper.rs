//! The elevated helper behind `--setup`. The window starts it once, for the first change, and it
//! ends with the window. It serves one user on one private pipe.

use std::io::{self, ErrorKind};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::process::ExitCode;
use std::thread;
use std::time::Duration;

use tokio::sync::{broadcast, watch};
use vk_core::config::{Dns, LogLevel, Mode, ServiceConfig};
use vk_core::draft::Draft;
use vk_core::install::{Action as Move, Cause, Kind, Outcome, Refusal, Step};
use vk_core::ports::Observer;
use vk_core::preflight::{Flags, Line, PortOwner, Reply};
use vk_core::reports::redact;
use vk_core::status::{Status, evaluate};
use vk_wire::from_draft;
use vk_wire::v1::{self, command::Action};
use windows_sys::Win32::Foundation::WAIT_OBJECT_0;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, INFINITE, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_SYNCHRONIZE, WaitForSingleObject,
};

use crate::dns_policy::wmi_cause;
use crate::observe::WindowsObserver;
use crate::owner::{Operation, OperationOwner, Worker, failure};
use crate::pipe::{Host, Security};
use crate::reason;
use crate::setup::{self, Change, Moment, Request, Target, Trouble, Ui, user_of};

/// The window adds 32 random hexadecimal digits.
pub const PIPE_PREFIX: &str = r"\\.\pipe\VasleshKon-setup-";
const BUSY_CHECK: Duration = Duration::from_millis(200);

/// `args` are the pipe name, the SID of the window's user and the window's process id. They come
/// from an unelevated process, so each one is checked.
pub fn run(args: &[&str]) -> io::Result<ExitCode> {
    let caller = Caller::parse(args)?;
    // Refuses anything but the elevated product, before a pipe exists.
    let target = Target::real()?;
    let ledger = target.prepare_storage()?.join(setup::LEDGER);
    let user = caller.user.clone();
    serve(caller, Setup { user }, &ledger)?;
    // The window of a portable copy is gone. It removed its work before, unless it crashed.
    if WindowsObserver::from_env().is_ok_and(|observer| observer.portable_installed()) {
        setup::carry_out(
            Target::real()?,
            request(Kind::Remove, ServiceConfig::default(), String::new()),
            &Nobody,
            &mut |_, _| {},
        )?;
    }
    // Now that the ledger is closed, which a removal could not delete with its folder.
    target.tidy();
    Ok(ExitCode::SUCCESS)
}

/// The window that started this process.
pub struct Caller {
    pipe: String,
    user: String,
    pid: u32,
    process: OwnedHandle,
}

impl Caller {
    /// `args` as for `run`.
    pub fn parse(args: &[&str]) -> io::Result<Self> {
        let invalid = |what: &str| io::Error::new(ErrorKind::InvalidInput, what.to_owned());
        let &[pipe, user, window] = args else {
            return Err(invalid(
                "The setup helper is started by the VasleshKon window.",
            ));
        };
        if !is_pipe_name(pipe) {
            return Err(invalid("The pipe name is not valid."));
        }
        let pid = window
            .parse()
            .map_err(|_| invalid("The window's process id is not valid."))?;
        Ok(Self {
            pipe: pipe.into(),
            user: user.into(),
            pid,
            process: open_window(pid, user)?,
        })
    }
}

/// Serves `caller` and nobody else until its process ends. `ledger` has to be in a folder that
/// only administrators can write.
pub fn serve<W: Worker>(caller: Caller, worker: W, ledger: &Path) -> io::Result<()> {
    let window = caller.process;
    // SAFETY: the pseudo handle is always valid.
    let own = user_of(unsafe { GetCurrentProcess() })?;
    let epoch = format!("setup-{}-{:x}", std::process::id(), setup::random());
    let host = Host {
        pipe: caller.pipe,
        security: Security::new(&own, &[&caller.user])?,
        hello: vk_wire::hello(env!("CARGO_PKG_VERSION"), &epoch),
        // The open handle above keeps this number from being given to another process.
        client: Some(caller.pid),
    };
    let (events, _) = broadcast::channel(256);
    let owner = OperationOwner::new(worker, ledger, &epoch, events.clone())?;

    let (stop, stopped) = watch::channel(false);
    let lifetime = owner.lifetime();
    thread::Builder::new().spawn(move || {
        // SAFETY: the handle is open for as long as this thread runs.
        let result = unsafe { WaitForSingleObject(window.as_raw_handle(), INFINITE) };
        debug_assert_eq!(result, WAIT_OBJECT_0);
        // Nobody can answer any more, but a change that has begun is finished or undone.
        lifetime.abandon_questions();
        while lifetime.is_busy() {
            thread::sleep(BUSY_CHECK);
        }
        stop.send_replace(true);
    })?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    runtime.block_on(host.serve(owner, events, stopped, || {}))
}

fn is_pipe_name(name: &str) -> bool {
    name.strip_prefix(PIPE_PREFIX).is_some_and(|rest| {
        rest.len() == 32 && rest.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    })
}

/// The window's process, if it really belongs to that user.
fn open_window(pid: u32, user: &str) -> io::Result<OwnedHandle> {
    let access = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE;
    // SAFETY: no pointers are passed.
    let process = unsafe { OpenProcess(access, 0, pid) };
    if process.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the handle is valid and has no other owner.
    let process = unsafe { OwnedHandle::from_raw_handle(process) };
    if user_of(process.as_raw_handle())? != user {
        let message = "The window belongs to another user.";
        return Err(io::Error::new(ErrorKind::PermissionDenied, message));
    }
    Ok(process)
}

/// The date the original writes into the hosts block.
pub fn installed_now() -> String {
    // SAFETY: the structure is plain data and the pointer is valid for the call.
    let now = unsafe {
        let mut now = std::mem::zeroed();
        GetLocalTime(&mut now);
        now
    };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        now.wYear, now.wMonth, now.wDay, now.wHour, now.wMinute
    )
}

/// The settings a draft stands for. `None` if a name is unknown or no service is chosen.
pub fn config_of(draft: &Draft) -> Option<ServiceConfig> {
    if draft.services.is_empty() {
        return None;
    }
    Some(ServiceConfig {
        mode: Mode::from_name(&draft.mode)?,
        services: draft.services.clone(),
        dns: Dns::from_name(&draft.dns)?,
        bridge: draft.bridge,
        tray: draft.tray,
        manual_connect: draft.manual_connect,
        log: match draft.problems_only_log {
            true => LogLevel::Problems,
            false => LogLevel::Normal,
        },
    })
}

fn request(kind: Kind, config: ServiceConfig, user: String) -> Request {
    Request {
        kind,
        config,
        flags: Flags::default(),
        user,
        installed: installed_now(),
        change_profiles: false,
    }
}

/// Nobody watches or answers.
struct Nobody;

impl Ui for Nobody {
    fn heading(&self, _: &str) {}
    fn line(&self, _: &Line) {}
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

struct Setup {
    user: String,
}

impl Setup {
    fn carry_out(
        &self,
        kind: Kind,
        config: ServiceConfig,
        operation: &Operation,
    ) -> Result<(), v1::Failure> {
        let unavailable = |e: io::Error| failure(v1::ErrorCode::PermissionDenied, &reason(&e));
        let target = Target::real().map_err(unavailable)?;
        let request = request(kind, config, self.user.clone());
        let mut trail = Trail::default();
        let outcome = setup::carry_out(target, request, operation, &mut |moment, action| {
            trail.note(moment, action);
        })
        .map_err(|e| failure(v1::ErrorCode::Internal, &redact(&reason(&e))))?;
        failure_of(&outcome, &trail).map_or(Ok(()), Err)
    }

    fn change(&self, change: Change, operation: &Operation) -> Result<(), v1::Failure> {
        let target =
            Target::real().map_err(|e| failure(v1::ErrorCode::PermissionDenied, &reason(&e)))?;
        setup::change(target, change, operation).map_err(trouble)
    }
}

fn trouble(trouble: Trouble) -> v1::Failure {
    use v1::ErrorCode as Code;
    let (code, detail) = match trouble {
        Trouble::Refused(refusal) => return refused(refusal),
        Trouble::SetupOpen => (Code::SetupUnfinished, "the last setup did not finish"),
        Trouble::NotStarted => (Code::ServiceUnavailable, "the service did not start"),
        Trouble::PortTaken => (Code::PortBusy, "port 443 is in use"),
        Trouble::NotStopped => (Code::ServiceUnavailable, "the service did not stop"),
        Trouble::DnsUnchanged => (Code::Offline, "the system DNS is unchanged"),
        Trouble::DnsNotRestored => (Code::DnsFailed, "the system DNS could not be restored"),
    };
    failure(code, detail)
}

fn refused(refusal: Refusal) -> v1::Failure {
    use v1::ErrorCode as Code;
    let (code, detail) = match refusal {
        Refusal::Preflight(4) => (Code::PortBusy, "port 443 is in use"),
        Refusal::Preflight(_) => (Code::Unsupported, "unsupported Windows version"),
        Refusal::Cancelled => (Code::Cancelled, "cancelled"),
        Refusal::ForeignService => (Code::OwnerMismatch, "the service is not ours"),
        Refusal::WrongAccount => (Code::OwnerMismatch, "wrong service account"),
        Refusal::Redirected => (Code::OwnerMismatch, "the program folder is a link"),
        Refusal::Unreadable => (Code::PermissionDenied, "the system could not be read"),
        Refusal::NoJournal => (Code::PermissionDenied, "the journal could not be written"),
    };
    failure(code, detail)
}

/// How the window hears about an outcome. `None` means that it worked.
fn failure_of(outcome: &Outcome, trail: &Trail) -> Option<v1::Failure> {
    use v1::ErrorCode as Code;
    let (code, end) = match outcome {
        Outcome::Done { .. } => return None,
        Outcome::Refused(Refusal::Unreadable | Refusal::NoJournal) if !trail.failed.is_empty() => {
            (Code::PermissionDenied, "nothing was changed")
        }
        Outcome::Refused(refusal) => return Some(refused(*refusal)),
        Outcome::RolledBack(Cause::Cancelled) => (Code::Cancelled, "cancelled"),
        Outcome::RolledBack(Cause::Failed(step)) => (trail.code(*step), "everything was undone"),
        Outcome::RolledBack(Cause::Interrupted) => (Code::SetupFailed, "everything was undone"),
        Outcome::Unfinished(step) => (
            route_code(*step).unwrap_or(Code::SetupUnfinished),
            "not finished, and a repair is needed",
        ),
    };
    let detail = redact(&trail.describe(end));
    Some(failure(code, &detail))
}

/// A step that failed at the hosts file or the DNS rule. When installing, the DNS rule is the
/// second route, and its failure only counts because the hosts file failed as well.
fn route_code(step: Step) -> Option<v1::ErrorCode> {
    match step {
        Step::RouteHosts | Step::RouteDns | Step::DetachHosts => {
            Some(v1::ErrorCode::RouteIncomplete)
        }
        Step::DetachDns => Some(v1::ErrorCode::DnsFailed),
        _ => None,
    }
}

/// What a setup did, for the technical details of a failure.
#[derive(Default)]
struct Trail {
    last_done: Option<Step>,
    failed: Vec<Failed>,
}

struct Failed {
    action: String,
    /// `None` for anything but a step on the way forward.
    step: Option<Step>,
    code: v1::ErrorCode,
    text: String,
}

impl Trail {
    fn note(&mut self, moment: Moment, action: &Move) {
        match (moment, action) {
            // `Failed` came first if it did not work.
            (Moment::After, Move::Do(step))
                if self.failed.last().is_none_or(|f| f.step != Some(*step)) =>
            {
                self.last_done = Some(*step);
            }
            (Moment::Failed(error), action) => {
                let (action, step) = match action {
                    Move::Do(step) => (step.name().to_owned(), Some(*step)),
                    Move::Undo(step) => (format!("undo {}", step.name()), None),
                    Move::Check(_) => ("checks".to_owned(), None),
                    _ => ("journal".to_owned(), None),
                };
                let cause = wmi_cause(error).map(|wmi| {
                    let fields = wmi.fields().into_iter();
                    let fields = fields.map(|(name, value)| format!("\n  {name}: {value}"));
                    fields.collect::<String>()
                });
                self.failed.push(Failed {
                    action,
                    step,
                    code: code_of(step, error),
                    text: cause.unwrap_or_else(|| reason(error)),
                });
            }
            _ => {}
        }
    }

    fn code(&self, step: Step) -> v1::ErrorCode {
        let found = self.failed.iter().rev().find(|f| f.step == Some(step));
        found.map_or(v1::ErrorCode::SetupFailed, |failed| failed.code)
    }

    fn describe(&self, end: &str) -> String {
        let mut lines: Vec<_> = self
            .failed
            .iter()
            .map(|failed| format!("Failed at {}: {}", failed.action, failed.text))
            .collect();
        let last = self.last_done.map_or("none", Step::name);
        lines.push(format!("Last finished step: {last}"));
        lines.push(format!("Result: {end}"));
        lines.join("\n")
    }
}

/// What the person has to know about a step that failed.
fn code_of(step: Option<Step>, error: &io::Error) -> v1::ErrorCode {
    use v1::ErrorCode as Code;
    if let Some(code) = step.and_then(route_code) {
        return code;
    }
    if wmi_cause(error).is_some() {
        return Code::WindowsComponent;
    }
    match (error.kind(), step) {
        (ErrorKind::AddrInUse, _) => Code::PortBusy,
        (ErrorKind::PermissionDenied, _) => Code::PermissionDenied,
        (ErrorKind::NotFound, Some(Step::Stage | Step::ReplaceProgram)) => Code::FilesMissing,
        (_, Some(Step::StopOwner | Step::StartService | Step::ConfirmReady)) => {
            Code::ServiceUnavailable
        }
        _ => Code::SetupFailed,
    }
}

impl Worker for Setup {
    fn status(&self) -> Status {
        match WindowsObserver::from_env() {
            Ok(observer) => evaluate(&observer.observe()),
            // `run` found the same variables before this helper served anyone.
            Err(e) => unreachable!("{e}"),
        }
    }

    fn run(&self, action: Action, operation: &Operation) -> Result<(), v1::Failure> {
        match action {
            Action::Apply(apply) => {
                let draft = apply.draft.and_then(from_draft);
                let config = draft.as_ref().and_then(config_of).ok_or_else(|| {
                    failure(
                        v1::ErrorCode::InvalidSelection,
                        "the draft cannot be applied",
                    )
                })?;
                self.carry_out(Kind::Install, config, operation)
            }
            Action::Remove(_) => self.carry_out(Kind::Remove, ServiceConfig::default(), operation),
            Action::Start(_) => self.change(Change::Start(Flags::default()), operation),
            Action::Stop(_) => self.change(Change::Stop, operation),
            Action::SetSystemDns(dns) => {
                let cloudflare = dns.cloudflare;
                self.change(Change::SystemDns { cloudflare }, operation)
            }
            Action::ClearLog(_) => {
                let target = Target::real()
                    .map_err(|e| failure(v1::ErrorCode::PermissionDenied, &reason(&e)))?;
                target
                    .empty_log()
                    .map_err(|e| failure(v1::ErrorCode::PermissionDenied, &reason(&e)))?;
                operation.line(v1::Severity::Good, "Log cleared.");
                Ok(())
            }
            // The owner passes no other action on.
            _ => Err(failure(
                v1::ErrorCode::Unsupported,
                "not a change this helper makes",
            )),
        }
    }
}

impl Ui for Operation {
    fn heading(&self, text: &str) {
        Operation::line(self, v1::Severity::Heading, text);
    }

    fn line(&self, line: &Line) {
        let (severity, text) = match line {
            Line::Ok(text) => (v1::Severity::Good, text),
            Line::Info(text) => (v1::Severity::Info, text),
            Line::Bad(text) => (v1::Severity::Bad, text),
        };
        Operation::line(self, severity, text);
    }

    fn ask_conflicts(&self, names: Vec<String>) -> Reply {
        match self.ask(v1::QuestionKind::Conflicts, names) {
            v1::Choice::Keep => Reply::KeepConflicts,
            v1::Choice::Stop => Reply::StopConflicts,
            _ => Reply::Cancel,
        }
    }

    fn ask_port(&self, owner: &PortOwner) -> Reply {
        let (kind, name) = match &owner.service {
            Some(service) => (v1::QuestionKind::PortService, service),
            None => (v1::QuestionKind::PortProgram, &owner.name),
        };
        let choice = self.ask(kind, vec![name.clone()]);
        Reply::Port(choice == v1::Choice::Stop)
    }

    fn is_cancelled(&self) -> bool {
        Operation::is_cancelled(self)
    }
}

#[cfg(test)]
mod tests {
    use vk_core::services::Service;
    use vk_core::wmi::WmiError;

    use super::*;

    #[test]
    fn only_a_private_random_pipe_name_is_accepted() {
        let digits = "0123456789abcdef0123456789abcdef";
        assert!(is_pipe_name(&format!("{PIPE_PREFIX}{digits}")));
        for wrong in [
            String::new(),
            PIPE_PREFIX.to_owned(),
            format!("{PIPE_PREFIX}{}", &digits[1..]),
            format!("{PIPE_PREFIX}{digits}0"),
            format!("{PIPE_PREFIX}{}", digits.replace('0', "\\")),
            format!(r"\\server\pipe\VasleshKon-setup-{digits}"),
            format!(r"\\.\pipe\other-{digits}"),
        ] {
            assert!(!is_pipe_name(&wrong), "{wrong}");
        }
    }

    #[test]
    fn the_window_must_belong_to_the_user_it_names() {
        // SAFETY: the pseudo handle is always valid.
        let own = user_of(unsafe { GetCurrentProcess() }).unwrap();
        open_window(std::process::id(), &own).unwrap();
        let other = open_window(std::process::id(), "S-1-5-18").unwrap_err();
        assert_eq!(other.kind(), ErrorKind::PermissionDenied);
        // A process that does not exist.
        assert!(open_window(3, &own).is_err());
    }

    /// The arguments are checked first, and then the guard stops a test program.
    #[test]
    fn a_test_program_cannot_become_the_helper() {
        // SAFETY: the pseudo handle is always valid.
        let own = user_of(unsafe { GetCurrentProcess() }).unwrap();
        let pipe = format!("{PIPE_PREFIX}{}", "a".repeat(32));
        let pid = std::process::id().to_string();
        assert!(run(&[]).is_err());
        assert!(run(&["pipe", &own, &pid]).is_err());
        assert!(run(&[&pipe, &own, "x"]).is_err());
        let refused = run(&[&pipe, &own, &pid]).unwrap_err();
        assert!(refused.to_string().starts_with("Only a VasleshKon program"));
    }

    #[test]
    fn a_draft_becomes_a_config_or_nothing() {
        let draft = Draft {
            services: vec![Service::Roblox],
            mode: "oob2".into(),
            dns: "quad9".into(),
            bridge: false,
            tray: false,
            manual_connect: false,
            problems_only_log: true,
        };
        let config = config_of(&draft).unwrap();
        assert_eq!((config.mode, config.dns), (Mode::Oob2, Dns::Quad9));
        assert_eq!(config.log, LogLevel::Problems);
        // What is written has to be accepted by the service that reads it.
        assert_eq!(ServiceConfig::parse(&config.to_file_text()), Ok(config));
        for change in [
            |d: &mut Draft| d.services.clear(),
            |d: &mut Draft| d.mode = "fast".into(),
            |d: &mut Draft| d.dns = "isp".into(),
        ] {
            let mut wrong = draft.clone();
            change(&mut wrong);
            assert_eq!(config_of(&wrong), None);
        }
    }

    #[test]
    fn every_outcome_but_done_is_a_failure() {
        use v1::ErrorCode as Code;
        let done = Outcome::Done {
            warnings: vec![Step::SetTray],
        };
        assert!(failure_of(&done, &Trail::default()).is_none());
        for (outcome, code) in [
            (Outcome::Refused(Refusal::Preflight(4)), Code::PortBusy),
            (Outcome::Refused(Refusal::Preflight(3)), Code::Unsupported),
            (Outcome::Refused(Refusal::Cancelled), Code::Cancelled),
            (Outcome::RolledBack(Cause::Cancelled), Code::Cancelled),
            (
                Outcome::Refused(Refusal::ForeignService),
                Code::OwnerMismatch,
            ),
            (
                Outcome::RolledBack(Cause::Failed(Step::Stage)),
                Code::SetupFailed,
            ),
            (Outcome::Unfinished(Step::RouteHosts), Code::RouteIncomplete),
            (Outcome::Unfinished(Step::DetachDns), Code::DnsFailed),
            (
                Outcome::Unfinished(Step::DeleteFiles),
                Code::SetupUnfinished,
            ),
        ] {
            let failure = failure_of(&outcome, &Trail::default()).unwrap();
            assert_eq!(failure.code(), code, "{outcome:?}");
        }
    }

    /// Every one of these used to reach the window as "the proxy failed to start", with advice
    /// about port 443.
    #[test]
    fn a_failed_step_says_what_really_failed() {
        use v1::ErrorCode as Code;
        let wmi = || {
            io::Error::other(WmiError {
                code: 0x8004_1002,
                operation: "read the class",
                namespace: r"ROOT\Microsoft\Windows\DNS".into(),
                class: "PS_DnsClientNrptRule".into(),
                member: "Get".into(),
            })
        };
        let kind = |kind: ErrorKind| io::Error::new(kind, "why");
        for (step, error, code) in [
            (Step::BackUp, wmi(), Code::WindowsComponent),
            (Step::DetachDns, wmi(), Code::DnsFailed),
            (Step::RouteDns, wmi(), Code::RouteIncomplete),
            (Step::Stage, kind(ErrorKind::NotFound), Code::FilesMissing),
            (
                Step::Register,
                kind(ErrorKind::PermissionDenied),
                Code::PermissionDenied,
            ),
            (Step::Register, kind(ErrorKind::Other), Code::SetupFailed),
            (
                Step::StartService,
                kind(ErrorKind::Other),
                Code::ServiceUnavailable,
            ),
            (
                Step::ConfirmReady,
                kind(ErrorKind::Other),
                Code::ServiceUnavailable,
            ),
            (
                Step::ConfirmReady,
                kind(ErrorKind::AddrInUse),
                Code::PortBusy,
            ),
        ] {
            let mut trail = Trail::default();
            trail.note(Moment::Failed(&error), &Move::Do(step));
            trail.note(Moment::After, &Move::Do(step));
            let outcome = Outcome::RolledBack(Cause::Failed(step));
            let failure = failure_of(&outcome, &trail).unwrap();
            assert_eq!(failure.code(), code, "{step:?}");
        }
    }

    #[test]
    fn the_details_name_the_step_the_code_and_the_way_back() {
        let mut trail = Trail::default();
        trail.note(Moment::After, &Move::Do(Step::BackUp));
        let error = io::Error::other(WmiError {
            code: 0x8004_1002,
            operation: "read the class",
            class: "PS_DnsClientNrptRule".into(),
            ..WmiError::default()
        });
        trail.note(Moment::Failed(&error), &Move::Do(Step::Stage));
        trail.note(Moment::After, &Move::Do(Step::Stage));
        let undone = io::Error::other(r"C:\Users\Someone\file is locked");
        trail.note(Moment::Failed(&undone), &Move::Undo(Step::Stage));
        let failure = failure_of(&Outcome::Unfinished(Step::Stage), &trail).unwrap();
        for part in [
            "Failed at stage:",
            "HRESULT: 0x80041002",
            "Symbol: WBEM_E_NOT_FOUND",
            "Class: PS_DnsClientNrptRule",
            "Failed at undo stage:",
            "Last finished step: back-up",
            "Result: not finished",
        ] {
            assert!(failure.detail.contains(part), "{part}: {}", failure.detail);
        }
        assert!(!failure.detail.contains("Someone"), "{}", failure.detail);
    }

    #[test]
    fn the_date_has_the_form_of_the_original() {
        let now = installed_now();
        let shape: String = now
            .chars()
            .map(|c| if c.is_ascii_digit() { '0' } else { c })
            .collect();
        assert_eq!(shape, "0000-00-00 00:00");
    }
}
