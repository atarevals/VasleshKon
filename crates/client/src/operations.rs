//! Work that outlives one call: the connection test (B-016) and changes. It runs on its own
//! thread, so reads never wait for it, and reports through events the window collects.

use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;

use prost::Message;
use vk_core::health::LastFailure;
use vk_core::status::Status;
use vk_wire::{
    to_line,
    v1::{self, command::Action, event::Payload},
};

use crate::helper::{Changer, Ended, Job};

/// Runs the whole test, giving each line to `print`, and returns its exit code. It stops
/// with `None` once `print` returns false.
pub type Diagnosis = Box<dyn FnOnce(&mut dyn FnMut(&str) -> bool) -> Option<u8> + Send>;

/// Far more than one test prints. A window that stopped listening loses the oldest.
const MOST_QUEUED: usize = 1024;

/// What one state owner numbers: snapshots and events share a sequence.
pub(crate) struct State {
    pub epoch: String,
    last: Mutex<Last>,
    work: Mutex<Work>,
}

#[derive(Default)]
pub(crate) struct Last {
    pub seq: u64,
    pub revision: u64,
    pub status: Option<Status>,
    pub active: Option<Active>,
}

/// The running operation, for the snapshots.
pub(crate) struct Active {
    pub id: String,
    /// The last reported progress of a change. `None` for a test, which changes nothing.
    pub phase: Option<i32>,
}

#[derive(Default)]
struct Work {
    started: u64,
    running: Option<Running>,
    events: VecDeque<v1::Event>,
    /// What the last finished test printed, for the report.
    output: Vec<String>,
    /// The last change, if it failed.
    failure: Option<LastFailure>,
    /// The last change: its command, without the id, and its operation. The window may not have
    /// got the reply and ask again.
    asked: Option<(String, Vec<u8>, String)>,
}

struct Running {
    id: String,
    cancelled: Arc<AtomicBool>,
    /// A change goes on after a cancel, until its own end. A test does not.
    is_change: bool,
}

// Nothing is left half changed by a panic, so a poisoned lock is still good.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl State {
    pub fn new(epoch: String) -> Self {
        Self {
            epoch,
            last: Mutex::default(),
            work: Mutex::default(),
        }
    }

    pub fn last(&self) -> MutexGuard<'_, Last> {
        lock(&self.last)
    }

    fn push(&self, work: &mut Work, operation: &str, payload: Payload) {
        self.push_with(&mut self.last(), work, operation, payload);
    }

    fn push_with(&self, last: &mut Last, work: &mut Work, operation: &str, payload: Payload) {
        last.seq += 1;
        if work.events.len() == MOST_QUEUED {
            work.events.pop_front();
        }
        work.events.push_back(v1::Event {
            epoch: self.epoch.clone(),
            seq: last.seq,
            operation_id: operation.into(),
            payload: Some(payload),
        });
    }

    /// Returns the operation id, or `None` while another test runs, when `job` is not built.
    /// `is_connection` keeps the output for the connection report.
    pub fn start(
        self: &Arc<Self>,
        is_connection: bool,
        job: impl FnOnce() -> Diagnosis,
    ) -> Option<String> {
        let mut work = lock(&self.work);
        if work.running.is_some() {
            return None;
        }
        let job = job();
        work.started += 1;
        let id = format!("diagnose-{}", work.started);
        let cancelled = Arc::new(AtomicBool::new(false));
        work.running = Some(Running {
            id: id.clone(),
            cancelled: cancelled.clone(),
            is_change: false,
        });
        self.last().active = Some(Active {
            id: id.clone(),
            phase: None,
        });
        let (state, operation) = (self.clone(), id.clone());
        thread::spawn(move || state.run(&operation, &cancelled, is_connection, job));
        Some(id)
    }

    fn run(
        &self,
        operation: &str,
        cancelled: &AtomicBool,
        is_connection: bool,
        job: Diagnosis,
    ) {
        let mut output = Vec::new();
        let code = catch_unwind(AssertUnwindSafe(|| {
            job(&mut |line| {
                // Under the lock, so no line can follow the end that `cancel` reports.
                let mut work = lock(&self.work);
                let listening = !cancelled.load(Ordering::Relaxed);
                if listening {
                    output.push(line.to_owned());
                    self.push(&mut work, operation, Payload::Line(to_line("", line)));
                }
                listening
            })
        }));
        let mut work = lock(&self.work);
        if cancelled.load(Ordering::Relaxed) {
            return;
        }
        work.running = None;
        self.last().active = None;
        let end = match code {
            Ok(code) => {
                if is_connection {
                    work.output = output;
                }
                Payload::Finished(v1::Finished {
                    code: code.map_or(1, u32::from),
                })
            }
            Err(_) => Payload::Failed(v1::Failure {
                code: v1::ErrorCode::Internal.into(),
                detail: "the connection test stopped unexpectedly".into(),
                ..Default::default()
            }),
        };
        self.push(&mut work, operation, end);
    }

    /// Starts a change in the background. `check` compares the machine with the revision the
    /// window saw. `confirm` reads it again and gives the snapshot for the event that ends this.
    pub fn start_change(
        self: &Arc<Self>,
        mut command: v1::Command,
        changer: Arc<dyn Changer>,
        check: impl FnOnce(&mut Last) -> Result<(), v1::Failure>,
        confirm: impl FnOnce(&mut Last) -> v1::Snapshot + Send + 'static,
    ) -> Result<String, v1::Failure> {
        let id = command.id.clone();
        let request = {
            command.id.clear();
            let request = command.encode_to_vec();
            command.id = id.clone();
            request
        };
        let mut work = lock(&self.work);
        match &work.asked {
            Some((last, same, operation)) if *last == id && *same == request => {
                return Ok(operation.clone());
            }
            Some((last, ..)) if *last == id => {
                return Err(v1::Failure {
                    code: v1::ErrorCode::DuplicateId.into(),
                    detail: "id of another command".into(),
                    ..Default::default()
                });
            }
            _ => {}
        }
        if work.running.is_some() {
            return Err(v1::Failure {
                code: v1::ErrorCode::ServiceUnavailable.into(),
                retryable: true,
                detail: "another operation is running".into(),
                ..Default::default()
            });
        }
        let operation = format!("change-{}", work.started + 1);
        let phase = match command.action {
            Some(Action::Remove(_) | Action::Stop(_)) => v1::Phase::Stopping,
            _ => v1::Phase::Starting,
        };
        {
            let mut last = self.last();
            check(&mut last)?;
            last.active = Some(Active {
                id: operation.clone(),
                phase: Some(phase.into()),
            });
        }
        work.started += 1;
        work.asked = Some((id, request, operation.clone()));
        let cancelled = Arc::new(AtomicBool::new(false));
        work.running = Some(Running {
            id: operation.clone(),
            cancelled: cancelled.clone(),
            is_change: true,
        });
        let job = Job {
            state: self.clone(),
            id: operation.clone(),
            cancelled,
        };
        let name = match &command.action {
            Some(Action::Apply(_)) => "Setup",
            Some(Action::Remove(_)) => "Uninstall",
            Some(Action::Start(_)) => "Start",
            Some(Action::Stop(_)) => "Stop",
            Some(Action::SetSystemDns(_)) => "System DNS",
            Some(Action::FixDiscord(_)) => "Discord repair",
            _ => "Change",
        };
        thread::spawn(move || {
            let change = AssertUnwindSafe(|| changer.change(&command, &job));
            let result = catch_unwind(change).unwrap_or(Err(Ended::Unknown));
            job.state.finish_change(&job.id, name, result, confirm);
        });
        Ok(operation)
    }

    fn finish_change(
        &self,
        operation: &str,
        name: &str,
        result: Result<(), Ended>,
        confirm: impl FnOnce(&mut Last) -> v1::Snapshot,
    ) {
        let mut work = lock(&self.work);
        let mut last = self.last();
        work.running = None;
        last.active = None;
        work.failure = match &result {
            Ok(()) => None,
            Err(Ended::Failed(failure)) => Some(LastFailure {
                operation: name.to_owned(),
                code: failure.code().as_str_name().to_owned(),
                detail: failure.detail.clone(),
            }),
            Err(Ended::Unknown) => Some(LastFailure {
                operation: name.to_owned(),
                code: "UNCONFIRMED".to_owned(),
                detail: "The setup helper ended before it said how the change went.".to_owned(),
            }),
        };
        let end = match result {
            Ok(()) => Payload::Confirmed(Box::new(confirm(&mut last))),
            Err(Ended::Failed(failure)) => Payload::Failed(v1::Failure {
                last_revision: last.revision,
                ..failure
            }),
            Err(Ended::Unknown) => {
                // The window takes a missing number for a lost event. It then reads the state
                // again and calls the change unconfirmed, which is the truth.
                last.seq += 1;
                Payload::Line(v1::Line {
                    severity: v1::Severity::Bad.into(),
                    time: String::new(),
                    text: "The setup ended unexpectedly.".into(),
                })
            }
        };
        self.push_with(&mut last, &mut work, operation, end);
    }

    /// Passes on what a running change says.
    pub fn send(&self, operation: &str, payload: Payload) {
        let mut work = lock(&self.work);
        let mut last = self.last();
        if let Payload::Progress(phase) = &payload
            && let Some(active) = &mut last.active
        {
            active.phase = Some(*phase);
        }
        self.push_with(&mut last, &mut work, operation, payload);
    }

    /// Whether `operation` is the running change.
    pub fn is_changing(&self, operation: &str) -> bool {
        let work = lock(&self.work);
        let running = work.running.as_ref();
        running.is_some_and(|running| running.is_change && running.id == operation)
    }

    /// Ends a running test at once, with exit code 1. The thread stops at its next line. A
    /// change is only asked to stop. False when `operation` is not the one running.
    pub fn cancel(&self, operation: &str) -> bool {
        let mut work = lock(&self.work);
        if let Some(running) = &work.running
            && running.is_change
            && running.id == operation
        {
            running.cancelled.store(true, Ordering::SeqCst);
            return true;
        }
        let Some(running) = work.running.take_if(|running| running.id == operation) else {
            return false;
        };
        running.cancelled.store(true, Ordering::Relaxed);
        self.last().active = None;
        let end = Payload::Finished(v1::Finished { code: 1 });
        self.push(&mut work, operation, end);
        true
    }

    /// The window is gone: stop working for it.
    pub fn close(&self) {
        if let Some(running) = lock(&self.work).running.take() {
            running.cancelled.store(true, Ordering::Relaxed);
        }
    }

    pub fn next_event(&self) -> Option<v1::Event> {
        lock(&self.work).events.pop_front()
    }

    pub fn last_failure(&self) -> Option<LastFailure> {
        lock(&self.work).failure.clone()
    }

    pub fn last_output(&self) -> String {
        lock(&self.work).output.join("\n")
    }
}
