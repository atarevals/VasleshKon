//! The connection test as the window drives it: a stand-in machine whose test the case
//! steps through line by line.

use std::collections::VecDeque;
use std::ptr::null_mut;
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::sleep;
use std::time::{Duration, Instant};

use prost::Message;
use vk_client::{
    Diagnosis, Dispatcher, INVALID_ARGUMENT, Machine, OK, SystemCheck, next_event, vk_free,
};
use vk_core::health::{Check, NETWORK, Status};
use vk_core::ports::Observer;
use vk_core::services::Service;
use vk_core::status::Facts;
use vk_wire::v1::{self, command::Action, event::Payload, reply::Result as Answer};

enum Step {
    Print(&'static str),
    End(u8),
    Panic,
}

/// What a case holds of one test: it feeds `steps` and hears whether each line was taken.
struct Run {
    steps: Sender<Step>,
    heard: Receiver<bool>,
    /// The services the test was asked for.
    asked: Receiver<Vec<Service>>,
}

/// The other end of a `Run`, held by the machine until the test starts.
type Script = (Receiver<Step>, Sender<bool>, Sender<Vec<Service>>);

impl Run {
    fn print(&self, line: &'static str) -> bool {
        self.steps.send(Step::Print(line)).unwrap();
        self.heard.recv_timeout(Duration::from_secs(5)).unwrap()
    }
}

#[derive(Default)]
struct Fake {
    next: Mutex<VecDeque<Script>>,
}

impl Observer for Fake {
    fn observe(&self) -> Facts {
        Facts {
            expected_exe: r"C:\Program Files\VasleshKon\VasleshKon-service.exe".into(),
            service: Ok(None),
            exe_present: Ok(false),
            config: Ok(None),
            hosts: Ok(String::new()),
            dns_rules: Ok(vec![]),
            adapters: Ok(vec![]),
            listeners: Ok(vec![]),
            processes: Ok(vec![]),
            windows_services: Ok(vec![]),
            running_drivers: Ok(vec![]),
            legacy_task: Ok(None),
            learned_method: Ok(None),
            // A setup was interrupted, which a test must not hide.
            setup_journal: Ok(Some("nonsense;".into())),
        }
    }
}

impl Machine for Fake {
    fn system_check(&self) -> SystemCheck {
        Box::new(|print| {
            let check = Check::new(NETWORK, "Port 443", Status::Fail);
            let check = check.note("In use by nginx on MY-PC at 203.0.113.7.");
            print("[!] Port 443: FAIL").then_some(vec![check])
        })
    }

    fn private_names(&self) -> Vec<String> {
        vec!["MY-PC".into()]
    }

    fn diagnosis(&self, services: Vec<Service>) -> Diagnosis {
        let (steps, heard, asked) = self.next.lock().unwrap().pop_front().unwrap();
        asked.send(services).unwrap();
        Box::new(move |print| {
            for step in steps {
                match step {
                    Step::Print(line) => {
                        let listening = print(line);
                        let _ = heard.send(listening);
                        if !listening {
                            return None;
                        }
                    }
                    Step::End(code) => return Some(code),
                    Step::Panic => panic!("a probe broke"),
                }
            }
            None
        })
    }
}

/// An owner with `runs` tests waiting to be started.
fn owner(runs: usize) -> (Dispatcher<Fake>, Vec<Run>) {
    let fake = Fake::default();
    let runs = (0..runs)
        .map(|_| {
            let (steps, script) = channel();
            let (taken, heard) = channel();
            let (wanted, asked) = channel();
            fake.next.lock().unwrap().push_back((script, taken, wanted));
            Run {
                steps,
                heard,
                asked,
            }
        })
        .collect();
    (Dispatcher::new(fake, "e1".into()), runs)
}

fn send(owner: &Dispatcher<Fake>, action: Action) -> Answer {
    let command = v1::Command {
        id: "c1".into(),
        expected_revision: 0,
        action: Some(action),
    };
    owner.dispatch(&command.encode_to_vec()).result.unwrap()
}

fn diagnose(owner: &Dispatcher<Fake>) -> Answer {
    let request = v1::Diagnose {
        services: vec![v1::Service::Discord.into(), v1::Service::Wattpad.into()],
        system: false,
    };
    send(owner, Action::Diagnose(request))
}

fn started(owner: &Dispatcher<Fake>) -> String {
    match diagnose(owner) {
        Answer::Accepted(accepted) => accepted.operation_id,
        other => panic!("not accepted: {other:?}"),
    }
}

fn cancel(owner: &Dispatcher<Fake>, operation_id: &str) -> Answer {
    let operation_id = operation_id.into();
    send(owner, Action::Cancel(v1::Cancel { operation_id }))
}

fn event(owner: &Dispatcher<Fake>) -> v1::Event {
    let clock = Instant::now();
    loop {
        if let Some(event) = owner.next_event() {
            return event;
        }
        assert!(clock.elapsed() < Duration::from_secs(5), "no event");
        sleep(Duration::from_millis(5));
    }
}

fn snapshot(owner: &Dispatcher<Fake>) -> v1::Snapshot {
    let request = Action::RefreshStatus(v1::RefreshStatus {});
    match send(owner, request) {
        Answer::Snapshot(snapshot) => snapshot,
        other => panic!("no snapshot: {other:?}"),
    }
}

fn report(owner: &Dispatcher<Fake>) -> String {
    let request = v1::GetReport {
        kind: v1::ReportKind::Connection.into(),
    };
    match send(owner, Action::GetReport(request)) {
        Answer::Report(text) => text,
        other => panic!("no report: {other:?}"),
    }
}

fn finished(code: u32) -> Option<Payload> {
    Some(Payload::Finished(v1::Finished { code }))
}

#[test]
fn a_snapshot_names_the_running_test_and_hides_nothing() {
    let (owner, runs) = owner(2);
    let active = || {
        let snapshot = snapshot(&owner);
        assert!(snapshot.setup_unfinished);
        assert_eq!(snapshot.phase(), v1::Phase::RepairNeeded);
        snapshot.active_operation
    };
    assert_eq!(active(), "");
    let id = started(&owner);
    assert_eq!(active(), id);
    runs[0].steps.send(Step::End(0)).unwrap();
    event(&owner);
    assert_eq!(active(), "");

    let id = started(&owner);
    assert_eq!(active(), id);
    cancel(&owner, &id);
    assert_eq!(active(), "");
}

#[test]
fn a_test_reports_each_line_then_its_exit_code_while_reads_go_on() {
    let (owner, runs) = owner(1);
    let id = started(&owner);

    assert!(runs[0].print("# Discord"));
    // A read is answered while the test is in the middle of its work.
    let seen = snapshot(&owner);
    assert!(runs[0].print("[+] discord.com direct"));
    runs[0].steps.send(Step::End(0)).unwrap();

    let events = [event(&owner), event(&owner), event(&owner)];
    assert!(
        events
            .iter()
            .all(|e| e.operation_id == id && e.epoch == "e1")
    );
    assert_eq!(events.each_ref().map(|e| e.seq), [1, 3, 4]);
    assert_eq!(seen.seq, 2, "snapshots and events share the sequence");
    let lines = events.each_ref().map(|e| match &e.payload {
        Some(Payload::Line(line)) => Some((line.severity(), line.text.clone())),
        _ => None,
    });
    assert_eq!(
        lines[..2],
        [
            Some((v1::Severity::Heading, "Discord".into())),
            Some((v1::Severity::Good, "discord.com direct".into())),
        ]
    );
    assert_eq!(events[2].payload, finished(0));
    assert_eq!(owner.next_event(), None);
    assert_eq!(
        runs[0].asked.recv().unwrap(),
        [Service::Discord, Service::Wattpad]
    );
    // The report carries what the test printed, markers and all.
    let report = report(&owner);
    assert!(
        report.contains("# Discord\r\n[+] discord.com direct"),
        "{report}"
    );
}

#[test]
fn a_failed_test_keeps_its_exit_code_and_a_broken_one_is_a_failure() {
    let (owner, runs) = owner(3);
    started(&owner);
    runs[0].print("[!] discord.com is blocked");
    runs[0].steps.send(Step::End(6)).unwrap();
    event(&owner);
    assert_eq!(event(&owner).payload, finished(6));

    started(&owner);
    runs[1].steps.send(Step::Panic).unwrap();
    let Some(Payload::Failed(failure)) = event(&owner).payload else {
        panic!("a panic must end the operation");
    };
    assert_eq!(failure.code(), v1::ErrorCode::Internal);
    // Neither the broken run nor the lock it held stops the next one.
    started(&owner);
}

#[test]
fn only_one_test_runs_at_a_time() {
    let (owner, runs) = owner(2);
    let first = started(&owner);
    let Answer::Failure(busy) = diagnose(&owner) else {
        panic!("a second test was accepted");
    };
    assert_eq!(busy.code(), v1::ErrorCode::ServiceUnavailable);
    assert!(busy.retryable);
    runs[0].steps.send(Step::End(0)).unwrap();
    event(&owner);
    assert_ne!(started(&owner), first);
}

#[test]
fn cancel_ends_the_test_at_once_and_silences_it() {
    let (owner, runs) = owner(2);
    let id = started(&owner);
    assert!(runs[0].print("[i] testing"));
    let Answer::Failure(unknown) = cancel(&owner, "diagnose-99") else {
        panic!("cancelled an operation that does not exist");
    };
    assert_eq!(unknown.field, "operation_id");

    let Answer::Accepted(accepted) = cancel(&owner, &id) else {
        panic!("not cancelled");
    };
    assert_eq!(accepted.operation_id, id);
    event(&owner);
    assert_eq!(event(&owner).payload, finished(1));
    // The next one may start before the old thread has noticed.
    started(&owner);
    assert!(
        !runs[0].print("[+] too late"),
        "the old test was not told to stop"
    );
    runs[1].print("[+] new");
    assert_ne!(event(&owner).operation_id, id);
    assert!(matches!(cancel(&owner, &id), Answer::Failure(_)));
}

#[test]
fn closing_the_owner_stops_a_running_test() {
    let (owner, runs) = owner(1);
    started(&owner);
    assert!(runs[0].print("[i] testing"));
    drop(owner);
    assert!(!runs[0].print("[i] still going"));
}

#[test]
fn a_test_needs_a_known_service() {
    let (owner, _runs) = owner(0);
    for services in [vec![], vec![0], vec![1, 9]] {
        let request = v1::Diagnose {
            services: services.clone(),
            system: false,
        };
        let Answer::Failure(failure) = send(&owner, Action::Diagnose(request)) else {
            panic!("accepted {services:?}");
        };
        assert_eq!(failure.code(), v1::ErrorCode::InvalidSelection);
    }
}

#[test]
fn events_cross_the_boundary_one_at_a_time() {
    let (owner, runs) = owner(1);
    let take = || {
        let (mut out, mut len) = (null_mut(), 7);
        // SAFETY: both outputs are locals.
        let status = unsafe { next_event(Some(&owner), &mut out, &mut len) };
        assert_eq!(status, OK);
        if out.is_null() {
            assert_eq!(len, 0);
            return None;
        }
        // SAFETY: `OK` hands over `len` bytes, released once right after the copy.
        let event = unsafe { v1::Event::decode(std::slice::from_raw_parts(out, len)) };
        unsafe { vk_free(out, len) };
        Some(event.unwrap())
    };
    assert_eq!(take(), None);
    started(&owner);
    assert!(runs[0].print("[+] one"));
    assert!(matches!(take().unwrap().payload, Some(Payload::Line(_))));
    assert_eq!(take(), None);

    let mut len = 0;
    // SAFETY: a null output is rejected before anything is written.
    let status = unsafe { next_event(Some(&owner), null_mut(), &mut len) };
    assert_eq!(status, INVALID_ARGUMENT);
}

fn report_of(owner: &Dispatcher<Fake>, kind: v1::ReportKind) -> String {
    match send(
        owner,
        Action::GetReport(v1::GetReport { kind: kind.into() }),
    ) {
        Answer::Report(text) => text,
        other => panic!("no report: {other:?}"),
    }
}

/// It works in the state after an interrupted setup, which `Fake` is in, and leaves the output of
/// the connection test alone.
#[test]
fn a_system_check_runs_on_its_own_and_ends_in_a_masked_report() {
    let (owner, _) = owner(0);
    let before = report_of(&owner, v1::ReportKind::System);
    assert!(before.contains("No system check has run."), "{before}");

    let request = v1::Diagnose {
        services: vec![],
        system: true,
    };
    assert!(matches!(
        send(&owner, Action::Diagnose(request)),
        Answer::Accepted(_)
    ));
    assert!(matches!(event(&owner).payload, Some(Payload::Line(_))));
    assert_eq!(event(&owner).payload, finished(6));

    let text = report_of(&owner, v1::ReportKind::System);
    let json = report_of(&owner, v1::ReportKind::SystemJson);
    let value: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(value["checks"][0]["status"], "FAIL");
    assert!(value["lastFailure"].is_null());
    for report in [&text, &json] {
        assert!(report.contains("Port 443"), "{report}");
        assert!(!report.contains("MY-PC"), "{report}");
        assert!(!report.contains("203.0.113.7"), "{report}");
    }
    let connection = report_of(&owner, v1::ReportKind::Connection);
    assert!(!connection.contains("Port 443: FAIL"), "{connection}");
}
