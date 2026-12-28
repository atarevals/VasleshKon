//! Changes through a helper in its own process, as in the product. The helper here is this test
//! program, started again without a prompt. Its worker only writes into the folder of one test.
#![cfg(windows)]

use std::fs;
use std::io;
use std::net::SocketAddr;
use std::os::windows::io::OwnedHandle;
use std::path::{Path, PathBuf};
use std::process::{Command as Process, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::sleep;
use std::time::{Duration, Instant};

use prost::Message;
use vk_client::{Desktop, Dispatcher, Elevated, Machine};
use vk_core::ports::Observer;
use vk_core::preflight::Line as Said;
use vk_core::status::{self, Facts, Listener, ProxyService, evaluate};
use vk_windows::desktop::Profiles;
use vk_windows::helper::{Caller, serve};
use vk_windows::owner::{Operation, Worker, failure};
use vk_wire::v1::{self, command::Action, event::Payload, reply::Result as Answer};

const ARGUMENTS: &str = "VK_TEST_HELPER_ARGUMENTS";
const FOLDER: &str = "VK_TEST_HELPER_FOLDER";
const WAIT: Duration = Duration::from_secs(20);

/// A machine whose whole state is in two files, so both processes see the same.
#[derive(Clone)]
struct Pc {
    folder: PathBuf,
    launches: Arc<AtomicU32>,
    /// What was done to Discord.
    discord: Arc<Mutex<Vec<Profiles>>>,
    discord_fails: bool,
    launch: fn(&Pc, &[&str]) -> io::Result<OwnedHandle>,
}

impl Observer for Pc {
    fn observe(&self) -> Facts {
        let read = |name: &str| fs::read_to_string(self.folder.join(name)).ok();
        let exe = r"C:\Program Files\VasleshKon\VasleshKon-service.exe";
        let state = read("state").unwrap_or_default();
        let running = state == "running";
        let listener = |port: u16| Listener {
            address: SocketAddr::from(([127, 0, 0, 1], port)),
            pid: 10,
        };
        Facts {
            expected_exe: exe.into(),
            service: Ok((!state.is_empty()).then(|| ProxyService {
                path: format!("\"{exe}\""),
                account: r"NT AUTHORITY\LocalService".into(),
                auto_start: true,
                demand_start: false,
                running,
                pid: if running { 10 } else { 0 },
            })),
            exe_present: Ok(!state.is_empty()),
            config: Ok((!state.is_empty()).then(|| "services=Discord,Roblox\r\n".into())),
            hosts: Ok(match state.is_empty() {
                true => String::new(),
                false => "# >>> VasleshKon BEGIN (generated automatically - do not edit)\n\
                          127.0.0.1 discord.com\n"
                    .into(),
            }),
            dns_rules: Ok(vec![]),
            adapters: Ok(vec![]),
            listeners: Ok(match running {
                true => vec![listener(443), listener(44380)],
                false => vec![],
            }),
            processes: Ok(vec![]),
            windows_services: Ok(vec![]),
            running_drivers: Ok(vec![]),
            legacy_task: Ok(None),
            learned_method: Ok(None),
            setup_journal: Ok(read("journal")),
        }
    }
}

impl Machine for Pc {}

impl Desktop for Pc {
    fn launch(&self, args: &[&str]) -> io::Result<OwnedHandle> {
        self.launches.fetch_add(1, Ordering::SeqCst);
        (self.launch)(self, args)
    }

    fn discord(&self, what: Profiles) -> io::Result<Option<Said>> {
        self.discord.lock().unwrap().push(what);
        match self.discord_fails {
            true => Err(io::Error::other("The file is locked.")),
            false => Ok(None),
        }
    }
}

fn start_helper(pc: &Pc, args: &[&str]) -> io::Result<OwnedHandle> {
    assert_eq!(args[0], "--setup");
    let child = Process::new(std::env::current_exe()?)
        .args(["--exact", "the_helper_process"])
        .env(ARGUMENTS, args[1..].join(" "))
        .env(FOLDER, &pc.folder)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    Ok(child.into())
}

/// Not a test of its own: the other tests start this program again to be the helper.
#[test]
fn the_helper_process() {
    let Ok(args) = std::env::var(ARGUMENTS) else {
        return;
    };
    let folder = PathBuf::from(std::env::var_os(FOLDER).unwrap());
    let args: Vec<&str> = args.split(' ').collect();
    let ledger = folder.join("ledger.txt");
    serve(Caller::parse(&args).unwrap(), Fake { folder }, &ledger).unwrap();
}

struct Fake {
    folder: PathBuf,
}

impl Fake {
    fn write(&self, name: &str, text: &str) {
        fs::write(self.folder.join(name), text).unwrap();
    }
}

impl Worker for Fake {
    fn status(&self) -> status::Status {
        evaluate(&pc(&self.folder).observe())
    }

    fn run(&self, action: Action, operation: &Operation) -> Result<(), v1::Failure> {
        let ran = fs::read_to_string(self.folder.join("ran")).unwrap_or_default();
        self.write("ran", &format!("{ran}x"));
        let cancelled = || failure(v1::ErrorCode::Cancelled, "cancelled");
        match action {
            Action::Apply(_) => {
                let names = vec!["GoodbyeDPI".into(), "zapret".into()];
                match operation.ask(v1::QuestionKind::Conflicts, names) {
                    v1::Choice::Stop => self.write("state", "running"),
                    _ => return Err(cancelled()),
                }
            }
            Action::Start(_) => {
                operation.progress(v1::Phase::Starting);
                operation.line(v1::Severity::Good, "Windows background service running.");
                self.write("state", "running");
            }
            Action::Stop(_) => self.write("state", "stopped"),
            Action::SetSystemDns(_) => {
                operation.line(v1::Severity::Info, "waiting");
                while !operation.is_cancelled() {
                    sleep(Duration::from_millis(5));
                }
                return Err(cancelled());
            }
            // Dies before and after its commit point.
            Action::Remove(_) => {
                self.write("journal", "nonsense;");
                std::process::exit(9);
            }
            Action::ClearLog(_) => {
                self.write("state", "running");
                std::process::exit(9);
            }
            _ => unreachable!(),
        }
        Ok(())
    }
}

fn pc(folder: &Path) -> Pc {
    Pc {
        folder: folder.to_owned(),
        launches: Arc::default(),
        discord: Arc::default(),
        discord_fails: false,
        launch: start_helper,
    }
}

/// The window: the dispatcher behind the DLL, and what the app keeps of it.
struct Window {
    pc: Pc,
    dispatcher: Dispatcher<Pc>,
    seq: u64,
    revision: u64,
    commands: u32,
}

impl Window {
    fn new(name: &str, state: &str, change: impl FnOnce(&mut Pc)) -> Self {
        let program = std::env::current_exe().unwrap();
        let folder = program.with_file_name(format!("helper-{name}-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        if !state.is_empty() {
            fs::write(folder.join("state"), state).unwrap();
        }
        let mut pc = pc(&folder);
        change(&mut pc);
        let changer = Arc::new(Elevated::new(pc.clone()));
        let mut window = Self {
            dispatcher: Dispatcher::new(pc.clone(), "w1".into()).with_changer(changer),
            pc,
            seq: 0,
            revision: 0,
            commands: 0,
        };
        window.refresh();
        window
    }

    fn send(&mut self, action: Action) -> Answer {
        self.commands += 1;
        self.send_as(&format!("c{}", self.commands), action)
    }

    fn send_as(&self, id: &str, action: Action) -> Answer {
        let command = v1::Command {
            id: id.into(),
            expected_revision: self.revision,
            action: Some(action),
        };
        self.dispatcher
            .dispatch(&command.encode_to_vec())
            .result
            .unwrap()
    }

    fn refresh(&mut self) -> v1::Snapshot {
        let Answer::Snapshot(snapshot) = self.send(Action::RefreshStatus(v1::RefreshStatus {}))
        else {
            panic!("no snapshot");
        };
        assert_eq!(snapshot.epoch, "w1");
        (self.seq, self.revision) = (snapshot.seq, snapshot.revision);
        snapshot
    }

    fn accepted(&mut self, action: Action) -> String {
        match self.send(action) {
            Answer::Accepted(accepted) => accepted.operation_id,
            other => panic!("{other:?}"),
        }
    }

    fn event(&self) -> v1::Event {
        let give_up = Instant::now() + WAIT;
        loop {
            if let Some(event) = self.dispatcher.next_event() {
                assert_eq!(event.epoch, "w1");
                return event;
            }
            assert!(Instant::now() < give_up, "no event");
            sleep(Duration::from_millis(5));
        }
    }

    /// The next event, which must be the very next number, as the app expects.
    fn next(&mut self) -> Payload {
        let event = self.event();
        assert_eq!(event.seq, self.seq + 1, "{event:?}");
        self.seq = event.seq;
        event.payload.unwrap()
    }

    /// Everything up to the end of the change, with the lines on the way.
    fn end(&mut self) -> (Vec<String>, Payload) {
        let mut lines = Vec::new();
        loop {
            match self.next() {
                Payload::Line(line) => lines.push(line.text),
                Payload::Progress(_) => {}
                end => return (lines, end),
            }
        }
    }

    fn confirmed(&mut self) -> (Vec<String>, v1::Snapshot) {
        let (lines, end) = self.end();
        let Payload::Confirmed(snapshot) = end else {
            panic!("{lines:?} {end:?}");
        };
        assert_eq!(snapshot.seq, self.seq);
        assert_eq!(snapshot.active_operation, "");
        self.revision = snapshot.revision;
        (lines, *snapshot)
    }

    fn failed(&mut self) -> (Vec<String>, v1::Failure) {
        let (lines, end) = self.end();
        let Payload::Failed(failure) = end else {
            panic!("{lines:?} {end:?}");
        };
        (lines, failure)
    }

    fn launches(&self) -> u32 {
        self.pc.launches.load(Ordering::SeqCst)
    }

    fn discord(&self) -> Vec<Profiles> {
        self.pc.discord.lock().unwrap().clone()
    }

    /// How many changes the helper has begun.
    fn ran(&self) -> usize {
        fs::read(self.pc.folder.join("ran")).map_or(0, |ran| ran.len())
    }
}

fn start() -> Action {
    Action::Start(v1::Start {})
}

fn stop() -> Action {
    Action::Stop(v1::Stop {})
}

fn apply(restart_apps: bool) -> Action {
    Action::Apply(v1::Apply {
        draft: None,
        restart_apps,
    })
}

fn wait_for_cancel() -> Action {
    Action::SetSystemDns(v1::SetSystemDns { cloudflare: true })
}

fn cancel(operation_id: &str) -> Action {
    Action::Cancel(v1::Cancel {
        operation_id: operation_id.into(),
    })
}

fn code(answer: Answer) -> v1::ErrorCode {
    match answer {
        Answer::Failure(failure) => failure.code(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn reads_never_start_the_helper_and_offer_changes() {
    let mut window = Window::new("reads", "stopped", |_| {});
    let snapshot = window.refresh();
    let actions = snapshot.actions.unwrap();
    assert!(actions.can_apply && actions.can_start && actions.can_remove);
    window.send(Action::ReadLog(v1::ReadLog::default()));
    window.send(Action::EvaluateDraft(v1::EvaluateDraft::default()));
    assert_eq!(window.launches(), 0);
}

#[test]
fn a_second_change_uses_the_same_helper() {
    let mut window = Window::new("second", "stopped", |_| {});
    window.accepted(start());
    let (lines, snapshot) = window.confirmed();
    assert_eq!(snapshot.phase(), v1::Phase::Running);
    assert_eq!(
        lines,
        [
            "Windows background service running.",
            "Roblox is ready to open."
        ]
    );
    assert_eq!(window.discord(), [Profiles::BridgeOn, Profiles::Restart]);

    window.accepted(stop());
    let (_, snapshot) = window.confirmed();
    assert_eq!(snapshot.phase(), v1::Phase::Stopped);
    assert_eq!(window.discord()[2..], [Profiles::Clear]);
    assert_eq!((window.launches(), window.ran()), (1, 2));
}

#[test]
fn a_question_is_answered_through_the_window() {
    for (choice, ends_well) in [(v1::Choice::Stop, true), (v1::Choice::Cancel, false)] {
        let mut window = Window::new(&format!("question-{ends_well}"), "", |_| {});
        let operation_id = window.accepted(apply(false));
        let Payload::Question(question) = window.next() else {
            panic!("no question");
        };
        assert_eq!(question.names, ["GoodbyeDPI", "zapret"]);
        // While it waits, the snapshot shows the change and offers nothing else.
        let snapshot = window.refresh();
        assert_eq!(snapshot.active_operation, operation_id);
        assert_eq!(snapshot.phase(), v1::Phase::Starting);
        assert_eq!(snapshot.actions, Some(v1::AvailableActions::default()));
        assert_eq!(code(window.send(stop())), v1::ErrorCode::ServiceUnavailable);

        let answer = |operation_id: &str| {
            Action::Answer(v1::Answer {
                operation_id: operation_id.into(),
                question_id: question.id.clone(),
                choice: choice.into(),
            })
        };
        assert_eq!(
            code(window.send(answer("other"))),
            v1::ErrorCode::MalformedRequest
        );
        window.accepted(answer(&operation_id));
        if ends_well {
            let (_, snapshot) = window.confirmed();
            assert_eq!(snapshot.phase(), v1::Phase::Running);
            // Only the services did not change, so nothing is restarted.
            assert_eq!(window.discord(), [Profiles::BridgeOn]);
        } else {
            assert_eq!(window.failed().1.code(), v1::ErrorCode::Cancelled);
            assert_eq!(window.discord(), []);
        }
    }
}

#[test]
fn a_cancel_reaches_the_helper() {
    let mut window = Window::new("cancel", "stopped", |_| {});
    let operation_id = window.accepted(wait_for_cancel());
    assert!(matches!(window.next(), Payload::Line(line) if line.text == "waiting"));
    assert_eq!(
        code(window.send(cancel("other"))),
        v1::ErrorCode::MalformedRequest
    );
    window.accepted(cancel(&operation_id));
    assert_eq!(window.failed().1.code(), v1::ErrorCode::Cancelled);
    // It does not reach into the next change.
    window.accepted(start());
    window.confirmed();
}

#[test]
fn a_cancel_during_the_prompt_comes_before_the_change() {
    let mut window = Window::new("early-cancel", "stopped", |pc| {
        pc.launch = |pc, args| {
            while !pc.folder.join("approved").exists() {
                sleep(Duration::from_millis(5));
            }
            start_helper(pc, args)
        };
    });
    let operation_id = window.accepted(start());
    window.accepted(cancel(&operation_id));
    fs::write(window.pc.folder.join("approved"), "").unwrap();
    assert_eq!(window.failed().1.code(), v1::ErrorCode::Cancelled);
    assert_eq!(window.ran(), 0);
}

#[test]
fn a_declined_prompt_changes_nothing_and_is_asked_again_next_time() {
    let mut window = Window::new("declined", "stopped", |pc| {
        pc.launch = |_, _| Err(io::Error::from_raw_os_error(1223));
    });
    for launches in [1, 2] {
        window.accepted(start());
        let (lines, failure) = window.failed();
        assert_eq!((lines.len(), failure.code()), (0, v1::ErrorCode::Cancelled));
        assert_eq!(window.launches(), launches);
    }
    assert_eq!((window.ran(), window.discord().len()), (0, 0));
    assert_eq!(window.refresh().phase(), v1::Phase::Stopped);
}

#[test]
fn a_dead_helper_leaves_the_change_unconfirmed_and_is_replaced() {
    let before = Action::Remove(v1::Remove {});
    let after = Action::ClearLog(v1::ClearLog {});
    for (action, unfinished) in [(before, true), (after, false)] {
        let mut window = Window::new(&format!("death-{unfinished}"), "stopped", |_| {});
        let operation_id = window.accepted(action);
        // One number is missing, which the app takes for a lost event.
        let event = window.event();
        assert_eq!(event.seq, window.seq + 2);
        assert_eq!(event.operation_id, operation_id);
        assert!(matches!(event.payload, Some(Payload::Line(_))));
        let snapshot = window.refresh();
        assert_eq!(snapshot.active_operation, "");
        assert_eq!(snapshot.setup_unfinished, unfinished);
        assert_eq!(snapshot.phase() == v1::Phase::Running, !unfinished);
        // Nothing was tried again, and nothing was done to Discord.
        assert_eq!((window.launches(), window.ran()), (1, 1));
        assert_eq!(window.discord(), []);

        fs::write(window.pc.folder.join("journal"), "").unwrap();
        window.refresh();
        window.accepted(start());
        window.confirmed();
        assert_eq!((window.launches(), window.ran()), (2, 2));
    }
}

#[test]
fn a_pipe_of_another_process_gets_no_command() {
    let mut window = Window::new("impostor", "stopped", |pc| {
        pc.launch = |pc, args| {
            // This one serves the pipe, but the process that was started is another.
            start_helper(pc, args)?;
            let child = Process::new("ping.exe")
                .args(["-n", "10", "127.0.0.1"])
                .stdout(Stdio::null())
                .spawn()?;
            Ok(child.into())
        };
    });
    window.accepted(start());
    let (lines, failure) = window.failed();
    assert_eq!(failure.code(), v1::ErrorCode::ServiceUnavailable);
    assert!(lines[0].contains("is not the service"), "{lines:?}");
    assert_eq!(window.ran(), 0);
}

#[test]
fn a_command_is_carried_out_once_and_only_on_what_the_window_saw() {
    let mut window = Window::new("once", "stopped", |_| {});
    let first = window.send_as("same", stop());
    assert_eq!(window.send_as("same", stop()), first);
    assert_eq!(
        code(window.send_as("same", start())),
        v1::ErrorCode::DuplicateId
    );
    window.confirmed();
    assert_eq!(window.send_as("same", stop()), first);

    fs::write(window.pc.folder.join("state"), "running").unwrap();
    assert_eq!(code(window.send(stop())), v1::ErrorCode::StaleRevision);
    assert_eq!(window.ran(), 1);
}

#[test]
fn trouble_with_discord_is_a_line_and_not_a_failure() {
    let mut window = Window::new("discord-fails", "stopped", |pc| pc.discord_fails = true);
    window.accepted(start());
    let (lines, _) = window.confirmed();
    assert!(lines.contains(&"Discord was not updated: The file is locked.".into()));
}

#[test]
fn discord_is_repaired_without_the_helper() {
    let fix = || Action::FixDiscord(v1::FixDiscord {});
    let mut window = Window::new("fix", "running", |_| {});
    window.accepted(fix());
    let (lines, _) = window.confirmed();
    assert_eq!(lines, ["Connected Discord to the local update bridge."]);
    assert_eq!(window.discord(), [Profiles::Repair, Profiles::Restart]);

    let mut window = Window::new("fix-stopped", "stopped", |_| {});
    window.accepted(fix());
    let (lines, _) = window.failed();
    assert_eq!(
        lines,
        ["Install and start VasleshKon with Discord selected."]
    );
    assert_eq!((window.launches(), window.discord().len()), (0, 0));
}
