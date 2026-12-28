//! Runs the operations of the elevated helper, one at a time and each one at most once.
//!
//! A command is written to the ledger before its operation starts. A client that lost the reply
//! can therefore send the command again, also to the next helper, without repeating its effects.

use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use prost::Message;
use tokio::sync::broadcast;
use vk_core::install::is_id;
use vk_core::status::Status;
use vk_wire::to_snapshot;
use vk_wire::v1::{self, command::Action, event::Payload, reply::Result as Answer};

use crate::pipe::Owner;

/// How long a question stays open before the operation cancels itself.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(600);
/// How often a waiting operation looks for a cancel.
const CANCEL_CHECK: Duration = Duration::from_millis(100);

/// What the operations do. Everything here may block.
pub trait Worker: Send + Sync + 'static {
    fn status(&self) -> Status;
    /// Carries out a change. The state is read again afterwards and sent to the clients.
    fn run(&self, action: Action, operation: &Operation) -> Result<(), v1::Failure>;
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn failure(code: v1::ErrorCode, detail: &str) -> v1::Failure {
    v1::Failure {
        code: code.into(),
        detail: detail.into(),
        ..Default::default()
    }
}

/// Numbers and sends what the clients see.
#[derive(Clone)]
struct Outlet {
    epoch: String,
    seq: Arc<AtomicU64>,
    events: broadcast::Sender<v1::Event>,
}

impl Outlet {
    fn next(&self) -> u64 {
        self.seq.fetch_add(1, Ordering::SeqCst) + 1
    }

    fn send(&self, seq: u64, operation: &str, payload: Payload) {
        // Nobody may be listening.
        let _ = self.events.send(v1::Event {
            epoch: self.epoch.clone(),
            seq,
            operation_id: operation.into(),
            payload: Some(payload),
        });
    }
}

/// The running operation, as its worker sees it.
pub struct Operation {
    id: String,
    outlet: Outlet,
    phase: Arc<AtomicI32>,
    cancelled: Arc<AtomicBool>,
    /// The window is gone, so nobody will answer.
    abandoned: Arc<AtomicBool>,
    questions: AtomicU64,
    answers: Mutex<Receiver<(String, v1::Choice)>>,
}

impl Operation {
    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    pub fn progress(&self, phase: v1::Phase) {
        self.phase.store(phase.into(), Ordering::SeqCst);
        self.send(Payload::Progress(phase.into()));
    }

    pub fn line(&self, severity: v1::Severity, text: &str) {
        self.send(Payload::Line(v1::Line {
            severity: severity.into(),
            time: String::new(),
            text: text.into(),
        }));
    }

    /// Waits for the answer. No answer in time, or a cancel, counts as `Choice::Cancel`.
    pub fn ask(&self, kind: v1::QuestionKind, names: Vec<String>) -> v1::Choice {
        let number = self.questions.fetch_add(1, Ordering::SeqCst) + 1;
        let id = format!("{}-q{number}", self.id);
        let answers = lock(&self.answers);
        self.send(Payload::Question(v1::Question {
            id: id.clone(),
            kind: kind.into(),
            names,
        }));
        let deadline = Instant::now() + ANSWER_TIMEOUT;
        let abandoned = || self.abandoned.load(Ordering::SeqCst);
        while !self.is_cancelled() && !abandoned() && Instant::now() < deadline {
            match answers.recv_timeout(CANCEL_CHECK) {
                Ok((question, choice)) if question == id => return choice,
                // An answer to an earlier question.
                Ok(_) | Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        v1::Choice::Cancel
    }

    fn send(&self, payload: Payload) {
        self.outlet.send(self.outlet.next(), &self.id, payload);
    }
}

/// The operation in progress, as the owner sees it.
struct Active {
    id: String,
    /// The last reported progress.
    phase: Arc<AtomicI32>,
    cancelled: Arc<AtomicBool>,
    answers: SyncSender<(String, v1::Choice)>,
}

pub struct OperationOwner<W> {
    worker: Arc<W>,
    ledger: Ledger,
    outlet: Outlet,
    active: Arc<Mutex<Option<Active>>>,
    abandoned: Arc<AtomicBool>,
}

/// Lets the helper end properly once its window is gone.
pub struct Lifetime {
    active: Arc<Mutex<Option<Active>>>,
    abandoned: Arc<AtomicBool>,
}

impl Lifetime {
    /// Answers every question with a cancel from now on. Work in progress goes on.
    pub fn abandon_questions(&self) {
        self.abandoned.store(true, Ordering::SeqCst);
    }

    pub fn is_busy(&self) -> bool {
        lock(&self.active).is_some()
    }
}

impl<W: Worker> OperationOwner<W> {
    /// `ledger` has to be in a folder that only administrators can write.
    pub fn new(
        worker: W,
        ledger: &Path,
        epoch: &str,
        events: broadcast::Sender<v1::Event>,
    ) -> io::Result<Self> {
        Ok(Self {
            worker: Arc::new(worker),
            ledger: Ledger::open(ledger)?,
            outlet: Outlet {
                epoch: epoch.into(),
                seq: Arc::default(),
                events,
            },
            active: Arc::default(),
            abandoned: Arc::default(),
        })
    }

    pub fn lifetime(&self) -> Lifetime {
        Lifetime {
            active: self.active.clone(),
            abandoned: self.abandoned.clone(),
        }
    }

    fn change(&mut self, id: &str, expected: u64, action: Action) -> Answer {
        let revision = self.ledger.revision;
        let refuse = |code, detail| {
            Answer::Failure(v1::Failure {
                last_revision: revision,
                ..failure(code, detail)
            })
        };
        if !is_id(id) {
            return refuse(v1::ErrorCode::MalformedRequest, "invalid command id");
        }
        let request = fingerprint(expected, &action);
        let accepted = |revision| {
            Answer::Accepted(v1::Accepted {
                operation_id: operation_id(revision),
            })
        };
        match self.ledger.done.get(id) {
            Some((same, revision)) if *same == request => return accepted(*revision),
            Some(_) => return refuse(v1::ErrorCode::DuplicateId, "id of another command"),
            None => {}
        }
        let mut active = lock(&self.active);
        if active.is_some() {
            let busy = failure(v1::ErrorCode::ServiceUnavailable, "an operation is running");
            return Answer::Failure(v1::Failure {
                retryable: true,
                last_revision: revision,
                ..busy
            });
        }
        // The client decided on what it saw, which is no longer true.
        if expected != revision {
            return refuse(v1::ErrorCode::StaleRevision, "the state has changed");
        }
        if self.ledger.commit(id, request).is_err() {
            return refuse(v1::ErrorCode::Internal, "the ledger cannot be written");
        }

        let revision = self.ledger.revision;
        let phase = match action {
            Action::Remove(_) | Action::Stop(_) => v1::Phase::Stopping,
            _ => v1::Phase::Starting,
        };
        let phase = Arc::new(AtomicI32::new(phase.into()));
        let cancelled = Arc::new(AtomicBool::new(false));
        let (sender, answers) = sync_channel(8);
        let operation = Operation {
            id: operation_id(revision),
            outlet: self.outlet.clone(),
            phase: phase.clone(),
            cancelled: cancelled.clone(),
            abandoned: self.abandoned.clone(),
            questions: AtomicU64::new(0),
            answers: Mutex::new(answers),
        };
        *active = Some(Active {
            id: operation.id.clone(),
            phase,
            cancelled,
            answers: sender,
        });
        let (worker, slot) = (self.worker.clone(), self.active.clone());
        let started = thread::Builder::new().spawn(move || {
            let slot = FreeOnDrop(slot);
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                worker.run(action, &operation)
            }))
            .unwrap_or_else(|_| Err(failure(v1::ErrorCode::Internal, "the operation panicked")));
            finish(&*worker, &operation, result, revision, slot);
        });
        if started.is_err() {
            *active = None;
            return refuse(v1::ErrorCode::Internal, "the operation could not start");
        }
        accepted(revision)
    }

    /// While an operation runs, the machine is between two states and its journal is open. The
    /// snapshot then shows the operation instead of what that looks like from outside.
    fn snapshot(&self) -> v1::Snapshot {
        let status = self.worker.status();
        let (epoch, revision) = (&self.outlet.epoch, self.ledger.revision);
        let active = lock(&self.active);
        let id = active.as_ref().map_or("", |active| &active.id);
        let mut snapshot = to_snapshot(status, epoch, self.outlet.next(), revision, id);
        if let Some(active) = &*active {
            snapshot.phase = active.phase.load(Ordering::SeqCst);
            snapshot.setup_unfinished = false;
            snapshot.actions = Some(v1::AvailableActions::default());
        }
        snapshot
    }

    /// Runs `act` on the operation with this id, if it is the one in progress.
    fn with_active(&self, id: &str, act: impl FnOnce(&Active)) -> Answer {
        match lock(&self.active).as_ref().filter(|active| active.id == id) {
            Some(active) => {
                act(active);
                Answer::Accepted(v1::Accepted {
                    operation_id: id.into(),
                })
            }
            None => Answer::Failure(v1::Failure {
                last_revision: self.ledger.revision,
                field: "operation_id".into(),
                ..failure(v1::ErrorCode::StaleRevision, "no such operation is running")
            }),
        }
    }
}

struct FreeOnDrop(Arc<Mutex<Option<Active>>>);

impl Drop for FreeOnDrop {
    fn drop(&mut self) {
        *lock(&self.0) = None;
    }
}

/// Tells the clients how it ended. Only the state that was read again may show success. The slot
/// is free before they hear of it, because they may send the next command at once.
fn finish<W: Worker>(
    worker: &W,
    operation: &Operation,
    result: Result<(), v1::Failure>,
    revision: u64,
    slot: FreeOnDrop,
) {
    let outlet = &operation.outlet;
    match result {
        Ok(()) => {
            let status = worker.status();
            drop(slot);
            let seq = outlet.next();
            let snapshot = to_snapshot(status, &outlet.epoch, seq, revision, "");
            outlet.send(seq, &operation.id, Payload::Confirmed(Box::new(snapshot)));
        }
        Err(failure) => {
            drop(slot);
            operation.send(Payload::Failed(v1::Failure {
                last_revision: revision,
                ..failure
            }));
        }
    }
}

fn operation_id(revision: u64) -> String {
    format!("op{revision}")
}

impl<W: Worker> Owner for OperationOwner<W> {
    fn handle(&mut self, command: v1::Command) -> v1::Reply {
        let result = match command.action {
            Some(Action::RefreshStatus(_)) => Answer::Snapshot(self.snapshot()),
            Some(Action::Cancel(cancel)) => self.with_active(&cancel.operation_id, |active| {
                active.cancelled.store(true, Ordering::SeqCst);
            }),
            Some(Action::Answer(answer)) => {
                let (question, choice) = (answer.question_id.clone(), answer.choice());
                self.with_active(&answer.operation_id, |active| {
                    // Full only if a client floods it. Then the question times out.
                    let _ = active.answers.try_send((question, choice));
                })
            }
            Some(
                action @ (Action::Apply(_)
                | Action::Remove(_)
                | Action::Start(_)
                | Action::Stop(_)
                | Action::SetSystemDns(_)
                | Action::ClearLog(_)),
            ) => self.change(&command.id, command.expected_revision, action),
            _ => Answer::Failure(failure(
                v1::ErrorCode::Unsupported,
                "not a change this helper makes",
            )),
        };
        v1::Reply {
            command_id: command.id,
            result: Some(result),
        }
    }
}

/// What makes two commands the same.
fn fingerprint(expected: u64, action: &Action) -> String {
    let command = v1::Command {
        id: String::new(),
        expected_revision: expected,
        action: Some(action.clone()),
    };
    let bytes = command.encode_to_vec();
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Every accepted command. A line starts with a line break and ends with a semicolon, so one that
/// was cut short is recognized. It was never accepted.
struct Ledger {
    file: File,
    /// Command id to its fingerprint and the revision it produced.
    done: HashMap<String, (String, u64)>,
    revision: u64,
}

impl Ledger {
    fn open(path: &Path) -> io::Result<Self> {
        let mut file = OpenOptions::new()
            .read(true)
            .append(true)
            .create(true)
            .open(path)?;
        let mut text = String::new();
        file.read_to_string(&mut text)?;
        let mut done = HashMap::new();
        let mut revision = 0;
        for line in text.lines().filter_map(|line| line.strip_suffix(';')) {
            let damaged = || io::Error::new(io::ErrorKind::InvalidData, "the ledger is damaged");
            let mut words = line.split(' ');
            let (Some(number), Some(id), Some(request), None) =
                (words.next(), words.next(), words.next(), words.next())
            else {
                return Err(damaged());
            };
            let number: u64 = number.parse().map_err(|_| damaged())?;
            if number <= revision || !is_id(id) {
                return Err(damaged());
            }
            revision = number;
            done.insert(id.to_owned(), (request.to_owned(), number));
        }
        Ok(Self {
            file,
            done,
            revision,
        })
    }

    fn commit(&mut self, id: &str, request: String) -> io::Result<()> {
        // The number is used up even if this fails, because the line may be on the disk.
        self.revision += 1;
        let line = format!("\n{} {id} {request};", self.revision);
        self.file.write_all(line.as_bytes())?;
        self.file.sync_all()?;
        self.done.insert(id.to_owned(), (request, self.revision));
        Ok(())
    }
}
