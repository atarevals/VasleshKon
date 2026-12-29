//! The C ABI that Flutter loads. Product rules stay in `vk-core`.
//!
//! `vk_invoke` takes an encoded `Command` and returns an encoded `Reply` that the caller
//! releases with `vk_free`.

mod helper;
mod machine;
mod operations;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr::{null_mut, slice_from_raw_parts_mut};
use std::sync::{Arc, Mutex, PoisonError};

use prost::Message;
use serde_json::{Value, json};
use vk_core::{
    draft,
    health::{Check, Report, Status as Health},
    log,
    reports::{JsonEntry, connection_report, discord_summary},
    status::{AvailableActions, Status, evaluate},
    updates,
};
use vk_wire::{
    MAX_FRAME_BYTES, catalog, decode_command, from_draft, from_link, to_draft_state, to_log_view,
    to_snapshot,
    v1::{self, command::Action, reply::Result as Answer},
};

pub use helper::{Changer, Ended, Job};
#[cfg(windows)]
pub use helper::{Desktop, Elevated};
pub use machine::{Machine, SystemCheck};
pub use operations::Diagnosis;

use operations::{Last, State};

const VERSION: &str = env!("CARGO_PKG_VERSION");
/// The commit, in a build by GitHub Actions.
const COMMIT: Option<&str> = option_env!("GITHUB_SHA");

/// A development build compares as the release it is heading for.
fn current_release() -> &'static str {
    VERSION.split('-').next().unwrap_or(VERSION)
}

pub const OK: i32 = 0;
/// A null pointer, or a request over `MAX_FRAME_BYTES`.
pub const INVALID_ARGUMENT: i32 = 1;
/// The call panicked, the reply was too large, or the machine paths are unknown.
pub const INTERNAL: i32 = 2;

/// Answers commands for one state owner.
pub struct Dispatcher<O> {
    observer: Arc<O>,
    state: Arc<State>,
    /// The results of the last system check.
    checks: Arc<Mutex<Vec<Check>>>,
    /// `None` in a build or test that only reads.
    changer: Option<Arc<dyn Changer>>,
}

impl<O: Machine> Dispatcher<O> {
    pub fn new(observer: O, epoch: String) -> Self {
        Self {
            observer: Arc::new(observer),
            state: Arc::new(State::new(epoch)),
            checks: Arc::default(),
            changer: None,
        }
    }

    pub fn with_changer(mut self, changer: Arc<dyn Changer>) -> Self {
        self.changer = Some(changer);
        self
    }

    /// The oldest event not yet collected.
    pub fn next_event(&self) -> Option<v1::Event> {
        self.state.next_event()
    }

    pub fn dispatch(&self, frame: &[u8]) -> v1::Reply {
        let command = match decode_command(frame) {
            Ok(command) => command,
            Err(reply) => return *reply,
        };
        let result = match command.action.clone() {
            Some(Action::RefreshStatus(_)) => Answer::Snapshot(self.snapshot()),
            Some(Action::GetCatalog(_)) => Answer::Catalog(v1::Catalog {
                version: VERSION.into(),
                ..catalog()
            }),
            Some(Action::EvaluateDraft(request)) => self.evaluate_draft(request.draft),
            Some(Action::ReadLog(request)) => {
                Answer::Log(to_log_view(log::view(&self.log(), request.issues_only)))
            }
            Some(Action::GetReport(request)) => self.report(request.kind()),
            Some(Action::CheckUpdate(_)) => Answer::NewerRelease(self.newer_release()),
            Some(Action::OpenLink(request)) => self.open_link(request.link()),
            Some(Action::Diagnose(request)) if request.system => self.check_system(),
            Some(Action::Diagnose(request)) => self.diagnose(request.services),
            Some(Action::Cancel(request)) => self.cancel(request.operation_id),
            Some(Action::Answer(request)) => self.answer(request),
            _ => self.change(command.clone()),
        };
        v1::Reply {
            command_id: command.id,
            result: Some(result),
        }
    }

    fn snapshot(&self) -> v1::Snapshot {
        // Held while observing, so a later `seq` never carries an older observation.
        let mut last = self.state.last();
        let status = look(&*self.observer, self.changer.is_some(), &mut last);
        last.seq += 1;
        let can_change = self.changer.is_some();
        show(
            &*self.observer,
            &self.state.epoch,
            can_change,
            status,
            &last,
        )
    }

    fn change(&self, command: v1::Command) -> Answer {
        let Some(changer) = &self.changer else {
            return read_only();
        };
        let choices = match &command.action {
            Some(Action::Apply(apply)) if self.observer.portable() => apply.draft.clone(),
            _ => None,
        };
        let expected = command.expected_revision;
        let check = |last: &mut Last| {
            look(&*self.observer, true, last);
            match last.revision == expected {
                true => Ok(()),
                false => Err(v1::Failure {
                    code: v1::ErrorCode::StaleRevision.into(),
                    last_revision: last.revision,
                    detail: "the state has changed".into(),
                    ..Default::default()
                }),
            }
        };
        let (observer, epoch) = (self.observer.clone(), self.state.epoch.clone());
        let confirm = move |last: &mut Last| {
            let status = look(&*observer, true, last);
            // The event that carries it takes the next number.
            last.seq += 1;
            let snapshot = show(&*observer, &epoch, true, status, last);
            last.seq -= 1;
            snapshot
        };
        match self
            .state
            .start_change(command, changer.clone(), check, confirm)
        {
            Ok(operation_id) => {
                // Not before: the saved choices are part of the state the command was checked against.
                if let Some(draft) = choices.and_then(from_draft) {
                    self.observer.remember(&draft);
                }
                Answer::Accepted(v1::Accepted { operation_id })
            }
            Err(failure) => Answer::Failure(failure),
        }
    }

    fn answer(&self, answer: v1::Answer) -> Answer {
        let operation_id = answer.operation_id;
        match &self.changer {
            Some(changer) if self.state.is_changing(&operation_id) => {
                changer.answer(answer.question_id, answer.choice);
                Answer::Accepted(v1::Accepted { operation_id })
            }
            Some(_) => not_running(),
            None => read_only(),
        }
    }

    fn log(&self) -> Vec<log::Row> {
        log::rows(&self.observer.log_tail())
    }

    fn evaluate_draft(&self, choices: Option<v1::Draft>) -> Answer {
        let Some(choices) = choices else {
            let code = v1::ErrorCode::MalformedRequest;
            return failure(code, "draft", "the draft is missing");
        };
        let Some(choices) = from_draft(choices) else {
            let code = v1::ErrorCode::InvalidSelection;
            return failure(code, "services", "an unknown service");
        };
        let status = evaluate(&self.observer.observe());
        Answer::Draft(to_draft_state(draft::evaluate(&choices, &status)))
    }

    fn report(&self, kind: v1::ReportKind) -> Answer {
        let clock = self.observer.clock();
        let rows = self.log();
        Answer::Report(match kind {
            v1::ReportKind::Unspecified => {
                let code = v1::ErrorCode::MalformedRequest;
                return failure(code, "kind", "the report kind is missing or unknown");
            }
            // shortcut: no antivirus names, which need a query this process does not make yet.
            v1::ReportKind::Connection => {
                let status = evaluate(&self.observer.observe());
                let method = status.applied.map(|applied| applied.mode);
                let windows = self.observer.windows_version();
                let method = method.unwrap_or_default();
                let output = self.state.last_output();
                connection_report(VERSION, clock, &windows, &[], &method, &output, &rows)
            }
            v1::ReportKind::Discord => discord_summary(
                VERSION,
                clock,
                &self.observer.discord_logs(),
                &rows,
                json_entry,
            ),
            v1::ReportKind::Log => log::copy_text(&rows),
            v1::ReportKind::System => self.system_report().text(),
            v1::ReportKind::SystemJson => to_json(&self.system_report()),
        })
    }

    /// Masked, so it may leave the program.
    fn system_report(&self) -> Report {
        let status = evaluate(&self.observer.observe());
        let mut about = vec![("VasleshKon", VERSION.to_owned())];
        about.extend(COMMIT.map(|commit| ("Build", commit.to_owned())));
        about.extend(self.observer.about());
        about.push(("Installation", format!("{:?}", status.phase)));
        let checks = self.checks.lock().unwrap_or_else(PoisonError::into_inner);
        let report = Report {
            about,
            checks: checks.clone(),
            failure: self.state.last_failure(),
        };
        report.masked(&self.observer.private_names())
    }

    fn check_system(&self) -> Answer {
        let checks = self.checks.clone();
        self.started(self.state.start(false, || {
            let check = self.observer.system_check();
            Box::new(move |print| {
                let found = check(print)?;
                let failed = found.iter().any(|check| check.status == Health::Fail);
                *checks.lock().unwrap_or_else(PoisonError::into_inner) = found;
                Some(if failed { 6 } else { 0 })
            })
        }))
    }

    fn open_link(&self, link: v1::Link) -> Answer {
        let Some(link) = from_link(link) else {
            let code = v1::ErrorCode::MalformedRequest;
            return failure(code, "link", "the link is missing or unknown");
        };
        match self.observer.open(link) {
            Ok(()) => Answer::Snapshot(self.snapshot()),
            Err(error) => failure(v1::ErrorCode::Internal, "link", &error.to_string()),
        }
    }

    /// Empty when there is no newer release or nothing could be read.
    fn newer_release(&self) -> String {
        let tag = self.observer.latest_release().unwrap_or_default();
        updates::newer_release(&tag, current_release())
            .unwrap_or_default()
            .into()
    }

    fn diagnose(&self, services: Vec<i32>) -> Answer {
        // The same names and numbers a draft uses.
        let chosen = from_draft(v1::Draft {
            services,
            ..Default::default()
        });
        let Some(chosen) = chosen.filter(|draft| !draft.services.is_empty()) else {
            let code = v1::ErrorCode::InvalidSelection;
            return failure(code, "services", "choose at least one known service");
        };
        self.started(
            self.state
                .start(true, || self.observer.diagnosis(chosen.services)),
        )
    }

    fn started(&self, operation: Option<String>) -> Answer {
        match operation {
            Some(operation_id) => Answer::Accepted(v1::Accepted { operation_id }),
            None => Answer::Failure(v1::Failure {
                code: v1::ErrorCode::ServiceUnavailable.into(),
                retryable: true,
                field: "action".into(),
                detail: "a connection test is already running".into(),
                ..Default::default()
            }),
        }
    }

    fn cancel(&self, operation_id: String) -> Answer {
        if !self.state.cancel(&operation_id) {
            return not_running();
        }
        if let Some(changer) = &self.changer
            && self.state.is_changing(&operation_id)
        {
            changer.cancel();
        }
        Answer::Accepted(v1::Accepted { operation_id })
    }
}

/// Reads the machine and counts a revision if anything differs from the last time.
fn look(observer: &impl Machine, can_change: bool, last: &mut Last) -> Status {
    let facts = observer.observe();
    let mut status = evaluate(&facts);
    // Exit must also stop our own service if it lost its listener.
    if facts.service.as_ref().is_ok_and(|service| {
        service
            .as_ref()
            .is_some_and(|s| s.running && vk_core::status::is_owned(&facts, s))
    }) {
        status.actions.can_stop = true;
        status.actions.can_start = false;
    }
    if !can_change {
        // `dispatch` refuses every action, so none may look available.
        status.actions = AvailableActions {
            setup: status.actions.setup,
            can_start: false,
            can_stop: false,
            can_remove: false,
            can_fix_discord: false,
        };
    }
    if last.status.as_ref() != Some(&status) {
        last.revision += 1;
        last.status = Some(status.clone());
    }
    status
}

/// While a change runs, the machine is between two states, so the snapshot shows the change
/// instead of what that looks like from outside.
fn show(
    observer: &impl Machine,
    epoch: &str,
    can_change: bool,
    status: Status,
    last: &Last,
) -> v1::Snapshot {
    let active = last.active.as_ref();
    let phase = active.and_then(|active| active.phase);
    // A change is meant to leave a journal open while it runs. A test never does.
    let id = active.filter(|_| phase.is_some()).map_or("", |a| &a.id);
    let mut snapshot = v1::Snapshot {
        latest_event: log::latest(&log::rows(&observer.log_tail())),
        portable: observer.portable(),
        ..to_snapshot(status, epoch, last.seq, last.revision, id)
    };
    if let Some(active) = active {
        snapshot.active_operation = active.id.clone();
    }
    match phase {
        Some(phase) => {
            snapshot.phase = phase;
            snapshot.actions = Some(v1::AvailableActions::default());
        }
        None => {
            if let Some(actions) = &mut snapshot.actions {
                actions.can_apply = can_change;
            }
        }
    }
    snapshot
}

fn read_only() -> Answer {
    let detail = "this build cannot change the machine";
    failure(v1::ErrorCode::Unsupported, "action", detail)
}

fn not_running() -> Answer {
    let code = v1::ErrorCode::MalformedRequest;
    failure(code, "operation_id", "no such operation is running")
}

impl<O> Drop for Dispatcher<O> {
    fn drop(&mut self) {
        self.state.close();
    }
}

fn failure(code: v1::ErrorCode, field: &str, detail: &str) -> Answer {
    Answer::Failure(v1::Failure {
        code: code.into(),
        field: field.into(),
        detail: detail.into(),
        ..Default::default()
    })
}

/// The same content as the text, for tools.
fn to_json(report: &Report) -> String {
    let about: serde_json::Map<_, _> = report
        .about
        .iter()
        .map(|(name, value)| ((*name).to_owned(), Value::from(value.as_str())))
        .collect();
    let checks: Vec<_> = report
        .checks
        .iter()
        .map(|check| {
            let error = check.error.as_ref().map(|error| {
                let fields = error.fields().into_iter();
                let fields = fields.map(|(name, value)| (name.to_owned(), Value::from(value)));
                fields.collect::<serde_json::Map<_, _>>()
            });
            json!({
                "group": check.group,
                "name": check.name,
                "status": check.status.name(),
                "note": check.note,
                "error": error,
            })
        })
        .collect();
    let failure = report.failure.as_ref().map(|failure| {
        json!({
            "operation": failure.operation,
            "code": failure.code,
            "detail": failure.detail,
        })
    });
    let all = json!({
        "about": about,
        "checks": checks,
        "lastFailure": failure,
        "advice": report.advice(),
    });
    format!("{all:#}")
}

fn json_entry(line: &str) -> Option<JsonEntry> {
    let value: Value = serde_json::from_str(line).ok()?;
    let object = value.as_object()?;
    // Numbers and the like read as their text, as the original's string casts did.
    let text = |key| match object.get(key) {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => text.clone(),
        Some(other) => other.to_string(),
    };
    Some(JsonEntry {
        target: text("target"),
        timestamp: text("timestamp"),
        level: text("level"),
        message: text("message"),
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn vk_abi_version() -> u32 {
    vk_wire::ABI_VERSION
}

/// The one state owner of this process. `None` when the machine paths are unknown.
#[cfg(windows)]
fn owner() -> Option<&'static Dispatcher<vk_windows::observe::WindowsObserver>> {
    use std::sync::OnceLock;
    use std::time::{SystemTime, UNIX_EPOCH};
    use vk_windows::observe::WindowsObserver;

    static DISPATCHER: OnceLock<Option<Dispatcher<WindowsObserver>>> = OnceLock::new();
    let dispatcher = catch_unwind(|| {
        DISPATCHER.get_or_init(|| {
            let started = SystemTime::now().duration_since(UNIX_EPOCH);
            let nanos = started.unwrap_or_default().as_nanos();
            let epoch = format!("{}-{nanos:x}", std::process::id());
            let observer = WindowsObserver::from_env().ok()?;
            let changer = Elevated::new(WindowsObserver::from_env().ok()?);
            Some(Dispatcher::new(observer, epoch).with_changer(Arc::new(changer)))
        })
    });
    dispatcher.ok().and_then(Option::as_ref)
}

/// # Safety
/// `request` must be readable for `len` bytes, and `out_ptr` and `out_len` writable.
/// Any of them may be null, which is rejected.
#[cfg(windows)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vk_invoke(
    request: *const u8,
    len: usize,
    out_ptr: *mut *mut u8,
    out_len: *mut usize,
) -> i32 {
    // SAFETY: the caller upholds the same contract.
    unsafe { invoke(owner(), request, len, out_ptr, out_len) }
}

/// Gives the oldest waiting `Event`, to be released with `vk_free`. With none waiting the
/// result is `OK` with a null pointer and no length. It never blocks on the machine.
///
/// # Safety
/// `out_ptr` and `out_len` must be writable. Either may be null, which is rejected.
#[cfg(windows)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vk_next_event(out_ptr: *mut *mut u8, out_len: *mut usize) -> i32 {
    // SAFETY: the caller upholds the same contract.
    unsafe { next_event(owner(), out_ptr, out_len) }
}

/// The body of `vk_next_event`.
///
/// # Safety
/// As for `vk_next_event`.
pub unsafe fn next_event<O: Machine>(
    dispatcher: Option<&Dispatcher<O>>,
    out_ptr: *mut *mut u8,
    out_len: *mut usize,
) -> i32 {
    // SAFETY: the caller says both are writable or null.
    if !unsafe { clear(out_ptr, out_len) } {
        return INVALID_ARGUMENT;
    }
    let Some(dispatcher) = dispatcher else {
        return INTERNAL;
    };
    let event = catch_unwind(AssertUnwindSafe(|| {
        dispatcher.next_event().map(|event| event.encode_to_vec())
    }));
    match event {
        Ok(None) => OK,
        // SAFETY: both pointers were checked above.
        Ok(Some(event)) => unsafe { give(event, out_ptr, out_len) },
        Err(_) => INTERNAL,
    }
}

/// Nulls the outputs. False when either cannot be written.
///
/// # Safety
/// Each pointer is null or writable.
unsafe fn clear(out_ptr: *mut *mut u8, out_len: *mut usize) -> bool {
    if out_ptr.is_null() || out_len.is_null() {
        return false;
    }
    // SAFETY: both were checked, and the caller says they are writable.
    unsafe {
        *out_ptr = null_mut();
        *out_len = 0;
    }
    true
}

/// Hands `bytes` to the caller, who returns them with `vk_free`.
///
/// # Safety
/// Both pointers are writable.
unsafe fn give(bytes: Vec<u8>, out_ptr: *mut *mut u8, out_len: *mut usize) -> i32 {
    if bytes.len() > MAX_FRAME_BYTES {
        return INTERNAL;
    }
    let bytes = bytes.into_boxed_slice();
    // SAFETY: the caller says both are writable.
    unsafe {
        *out_len = bytes.len();
        *out_ptr = Box::into_raw(bytes).cast();
    }
    OK
}

/// The body of `vk_invoke`, taking the dispatcher so tests can supply a fake machine.
/// On any result but `OK` the outputs are null and zero.
///
/// # Safety
/// As for `vk_invoke`.
pub unsafe fn invoke<O: Machine>(
    dispatcher: Option<&Dispatcher<O>>,
    request: *const u8,
    len: usize,
    out_ptr: *mut *mut u8,
    out_len: *mut usize,
) -> i32 {
    // SAFETY: the caller says both are writable or null.
    if !unsafe { clear(out_ptr, out_len) } {
        return INVALID_ARGUMENT;
    }
    if request.is_null() || len > MAX_FRAME_BYTES {
        return INVALID_ARGUMENT;
    }
    let Some(dispatcher) = dispatcher else {
        return INTERNAL;
    };
    // SAFETY: not null, bounded above, and readable per the caller.
    let frame = unsafe { std::slice::from_raw_parts(request, len) };
    let reply = catch_unwind(AssertUnwindSafe(|| {
        dispatcher.dispatch(frame).encode_to_vec()
    }));
    match reply {
        // SAFETY: both pointers were checked above.
        Ok(reply) => unsafe { give(reply, out_ptr, out_len) },
        Err(_) => INTERNAL,
    }
}

/// # Safety
/// `ptr` and `len` must be an unreleased pair from `vk_invoke`, or `ptr` must be null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vk_free(ptr: *mut u8, len: usize) {
    if ptr.is_null() || len > MAX_FRAME_BYTES {
        return;
    }
    // SAFETY: the pair describes the boxed slice that `invoke` gave away.
    drop(unsafe { Box::from_raw(slice_from_raw_parts_mut(ptr, len)) });
}
