//! The operation owner with a worker that only pretends. Files stay in Cargo's own folder.
#![cfg(windows)]

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio::sync::broadcast;
use vk_core::status::{Phase, Status, evaluate};
use vk_windows::observe::WindowsObserver;
use vk_windows::owner::{Operation, OperationOwner, Worker, failure};
use vk_windows::pipe::Owner;
use vk_wire::v1::{self, command::Action, event::Payload, reply::Result as Answer};

type Job = Box<dyn FnOnce(&Operation) -> Result<(), v1::Failure> + Send>;

/// Runs the jobs a test hands over, in order.
#[derive(Clone)]
struct Fake {
    runs: Arc<AtomicUsize>,
    jobs: Arc<Mutex<Receiver<Job>>>,
}

impl Worker for Fake {
    fn status(&self) -> Status {
        // Any real status will do. Reading one needs no rights and changes nothing.
        let mut status = evaluate(&vk_core::ports::Observer::observe(
            &WindowsObserver::from_env().unwrap(),
        ));
        status.phase = Phase::RepairNeeded;
        status.setup_unfinished = true;
        status
    }

    fn run(&self, _: Action, operation: &Operation) -> Result<(), v1::Failure> {
        self.runs.fetch_add(1, Ordering::SeqCst);
        let job = self.jobs.lock().unwrap().recv().unwrap();
        job(operation)
    }
}

struct Setup {
    owner: OperationOwner<Fake>,
    events: broadcast::Receiver<v1::Event>,
    jobs: Sender<Job>,
    runs: Arc<AtomicUsize>,
    ledger: PathBuf,
}

fn ledger(name: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("ledger-{name}.txt"));
    let _ = fs::remove_file(&path);
    path
}

impl Setup {
    fn open(ledger: PathBuf) -> Self {
        let (jobs, received) = channel();
        let runs = Arc::new(AtomicUsize::new(0));
        let worker = Fake {
            runs: runs.clone(),
            jobs: Arc::new(Mutex::new(received)),
        };
        let (sender, events) = broadcast::channel(64);
        Self {
            owner: OperationOwner::new(worker, &ledger, "e1", sender).unwrap(),
            events,
            jobs,
            runs,
            ledger,
        }
    }

    fn new(name: &str) -> Self {
        Self::open(ledger(name))
    }

    fn send(&mut self, id: &str, revision: u64, action: Action) -> Answer {
        let reply = self.owner.handle(v1::Command {
            id: id.into(),
            expected_revision: revision,
            action: Some(action),
        });
        assert_eq!(reply.command_id, id);
        reply.result.unwrap()
    }

    fn job(&self, job: impl FnOnce(&Operation) -> Result<(), v1::Failure> + Send + 'static) {
        self.jobs.send(Box::new(job)).unwrap();
    }

    fn event(&mut self) -> v1::Event {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            match self.events.try_recv() {
                Ok(event) => return event,
                Err(broadcast::error::TryRecvError::Empty) => {
                    assert!(Instant::now() < deadline, "no event");
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(e) => panic!("{e}"),
            }
        }
    }
}

fn stop() -> Action {
    Action::Stop(v1::Stop {})
}

fn accepted(operation: &str) -> Answer {
    Answer::Accepted(v1::Accepted {
        operation_id: operation.into(),
    })
}

fn code(answer: Answer) -> v1::ErrorCode {
    match answer {
        Answer::Failure(failure) => failure.code(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_repeated_command_runs_once_even_with_the_next_helper() {
    let mut setup = Setup::new("repeat");
    setup.job(|_| Ok(()));
    assert_eq!(setup.send("a", 0, stop()), accepted("op1"));
    let event = setup.event();
    assert_eq!(
        (event.operation_id.as_str(), event.epoch.as_str()),
        ("op1", "e1")
    );
    let Some(Payload::Confirmed(snapshot)) = event.payload else {
        panic!("{event:?}");
    };
    assert_eq!(
        (snapshot.revision, snapshot.phase()),
        (1, v1::Phase::RepairNeeded)
    );
    assert_eq!(snapshot.active_operation, "");

    assert_eq!(setup.send("a", 0, stop()), accepted("op1"));
    // The same id for something else, or decided on another state, is a mistake.
    let remove = Action::Remove(v1::Remove {});
    assert_eq!(code(setup.send("a", 0, remove)), v1::ErrorCode::DuplicateId);
    assert_eq!(code(setup.send("a", 1, stop())), v1::ErrorCode::DuplicateId);
    assert_eq!(setup.runs.load(Ordering::SeqCst), 1);

    let mut next = Setup::open(setup.ledger.clone());
    assert_eq!(next.send("a", 0, stop()), accepted("op1"));
    assert_eq!(
        code(next.send("b", 0, stop())),
        v1::ErrorCode::StaleRevision
    );
    assert_eq!(next.runs.load(Ordering::SeqCst), 0);
    next.job(|_| Ok(()));
    assert_eq!(next.send("b", 1, stop()), accepted("op2"));
}

#[test]
fn one_operation_at_a_time_and_the_next_right_after_its_end() {
    let mut setup = Setup::new("busy");
    let (release, wait) = channel::<()>();
    setup.job(move |_| {
        wait.recv()
            .map_err(|_| failure(v1::ErrorCode::Internal, ""))
    });
    assert_eq!(setup.send("a", 0, stop()), accepted("op1"));
    assert!(setup.owner.lifetime().is_busy());
    let Answer::Failure(busy) = setup.send("b", 1, stop()) else {
        panic!("two operations at once");
    };
    assert_eq!(
        (busy.code(), busy.retryable),
        (v1::ErrorCode::ServiceUnavailable, true)
    );
    // A repeat of the running one is not a second one.
    assert_eq!(setup.send("a", 0, stop()), accepted("op1"));
    let Answer::Snapshot(snapshot) =
        setup.send("r", 0, Action::RefreshStatus(v1::RefreshStatus {}))
    else {
        panic!("no snapshot");
    };
    assert_eq!(
        (snapshot.active_operation.as_str(), snapshot.revision),
        ("op1", 1)
    );

    for number in 2..20 {
        if number == 2 {
            release.send(()).unwrap();
        }
        setup.event();
        // No pause: the slot has to be free as soon as the end is announced.
        setup.job(|_| Ok(()));
        let id = format!("n{number}");
        let expected = accepted(&format!("op{number}"));
        assert_eq!(setup.send(&id, number - 1, stop()), expected);
    }
}

#[test]
fn questions_wait_for_their_own_answer_and_a_cancel_ends_them() {
    let mut setup = Setup::new("question");
    let (told, choices) = channel();
    setup.job(move |operation| {
        for _ in 0..2 {
            let kind = v1::QuestionKind::Conflicts;
            told.send(operation.ask(kind, vec!["zapret".into()]))
                .unwrap();
        }
        assert!(operation.is_cancelled());
        Err(failure(v1::ErrorCode::PermissionDenied, "cancelled"))
    });
    setup.send("a", 0, stop());
    let answer = |operation: &str, question: &str, choice: v1::Choice| {
        Action::Answer(v1::Answer {
            operation_id: operation.into(),
            question_id: question.into(),
            choice: choice.into(),
        })
    };
    let Some(Payload::Question(question)) = setup.event().payload else {
        panic!("no question");
    };
    assert_eq!((question.id.as_str(), question.names.len()), ("op1-q1", 1));
    let wrong = setup.send("x", 0, answer("op9", "op1-q1", v1::Choice::Stop));
    assert_eq!(code(wrong), v1::ErrorCode::StaleRevision);
    // An answer to another question is ignored.
    setup.send("y", 0, answer("op1", "op1-q7", v1::Choice::Stop));
    setup.send("z", 0, answer("op1", "op1-q1", v1::Choice::Keep));
    assert_eq!(choices.recv().unwrap(), v1::Choice::Keep);

    assert!(matches!(setup.event().payload, Some(Payload::Question(_))));
    let cancel = Action::Cancel(v1::Cancel {
        operation_id: "op1".into(),
    });
    assert_eq!(setup.send("c", 0, cancel), accepted("op1"));
    assert_eq!(choices.recv().unwrap(), v1::Choice::Cancel);
    let Some(Payload::Failed(failed)) = setup.event().payload else {
        panic!("no end");
    };
    assert_eq!(
        (failed.code(), failed.last_revision),
        (v1::ErrorCode::PermissionDenied, 1)
    );
}

#[test]
fn a_panic_ends_the_operation_and_frees_the_owner() {
    let mut setup = Setup::new("panic");
    setup.job(|_| panic!("a planned test panic"));
    setup.send("a", 0, stop());
    let Some(Payload::Failed(failed)) = setup.event().payload else {
        panic!("no end");
    };
    assert_eq!(failed.code(), v1::ErrorCode::Internal);
    setup.job(|_| Ok(()));
    assert_eq!(setup.send("b", 1, stop()), accepted("op2"));
}

#[test]
fn a_torn_line_is_ignored_and_a_damaged_ledger_is_refused() {
    let mut setup = Setup::new("torn");
    setup.job(|_| Ok(()));
    setup.send("a", 0, stop());
    setup.event();
    let append = |text: &str| {
        let mut file = OpenOptions::new().append(true).open(&setup.ledger).unwrap();
        file.write_all(text.as_bytes()).unwrap();
    };
    append("\n2 b 62");
    let mut next = Setup::open(setup.ledger.clone());
    next.job(|_| Ok(()));
    assert_eq!(next.send("b", 1, stop()), accepted("op2"));
    next.event();
    // The line after the torn one is read as well.
    let mut last = Setup::open(setup.ledger.clone());
    assert_eq!(last.send("b", 1, stop()), accepted("op2"));

    for damage in ["\n2 again 62;", "\nx c 62;", "\n9 c;", "\n9 ../c 62;"] {
        let whole = fs::read(&setup.ledger).unwrap();
        append(damage);
        let (sender, _events) = broadcast::channel(1);
        let (_jobs, received) = channel();
        let worker = Fake {
            runs: Arc::default(),
            jobs: Arc::new(Mutex::new(received)),
        };
        assert!(OperationOwner::new(worker, &setup.ledger, "e", sender).is_err());
        fs::write(&setup.ledger, whole).unwrap();
    }
}

#[test]
fn reads_and_unknown_commands_never_reach_the_worker() {
    let mut setup = Setup::new("other");
    let action = Action::ReadLog(v1::ReadLog::default());
    assert_eq!(code(setup.send("a", 0, action)), v1::ErrorCode::Unsupported);
    let invalid = setup.send("../a", 0, stop());
    assert_eq!(code(invalid), v1::ErrorCode::MalformedRequest);
    assert_eq!(setup.runs.load(Ordering::SeqCst), 0);
}

#[test]
fn a_running_operation_is_shown_instead_of_the_open_journal() {
    let refresh = || Action::RefreshStatus(v1::RefreshStatus {});
    let actions = [
        (Action::Apply(v1::Apply::default()), v1::Phase::Starting),
        (Action::Remove(v1::Remove {}), v1::Phase::Stopping),
    ];
    for (action, first) in actions {
        let mut setup = Setup::new("running");
        let (step, steps) = channel::<()>();
        setup.job(move |operation| {
            steps.recv().unwrap();
            operation.progress(v1::Phase::Stopping);
            steps.recv().unwrap();
            Ok(())
        });
        setup.send("a", 0, action);
        let mut snapshot = |id: &str| match setup.send(id, 0, refresh()) {
            Answer::Snapshot(snapshot) => snapshot,
            other => panic!("{other:?}"),
        };
        let running = snapshot("r1");
        assert_eq!((running.phase(), running.setup_unfinished), (first, false));
        assert_eq!(running.actions, Some(v1::AvailableActions::default()));
        step.send(()).unwrap();
        while snapshot("r2").phase() != v1::Phase::Stopping {
            std::thread::yield_now();
        }
        step.send(()).unwrap();
        // Afterwards the machine speaks for itself again.
        while !snapshot("r3").active_operation.is_empty() {
            std::thread::yield_now();
        }
        let after = snapshot("r4");
        assert_eq!(
            (after.phase(), after.setup_unfinished),
            (v1::Phase::RepairNeeded, true)
        );
    }
}

#[test]
fn a_question_ends_with_the_window_but_the_work_goes_on() {
    let mut setup = Setup::new("abandoned");
    let lifetime = setup.owner.lifetime();
    let (told, choices) = channel();
    let (release, wait) = channel::<()>();
    setup.job(move |operation| {
        let kind = v1::QuestionKind::PortProgram;
        told.send(operation.ask(kind, vec!["nginx".into()]))
            .unwrap();
        assert!(!operation.is_cancelled());
        wait.recv().unwrap();
        Ok(())
    });
    setup.send("a", 0, stop());
    setup.event();
    lifetime.abandon_questions();
    assert_eq!(choices.recv().unwrap(), v1::Choice::Cancel);
    assert!(lifetime.is_busy());
    release.send(()).unwrap();
    assert!(matches!(setup.event().payload, Some(Payload::Confirmed(_))));
    assert!(!lifetime.is_busy());
}
