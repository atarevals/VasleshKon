use std::fmt::Debug;

use prost::Message;
use vk_wire::{MAX_COMMAND_ID_BYTES, MAX_FRAME_BYTES, catalog, decode_command, v1::*};

fn round_trip<M: Message + Default + PartialEq + Debug>(message: M) {
    assert_eq!(
        M::decode(message.encode_to_vec().as_slice()).unwrap(),
        message
    );
}

fn hello() -> Hello {
    Hello {
        abi_version: vk_wire::ABI_VERSION,
        protocol_major: vk_wire::PROTOCOL_MAJOR,
        protocol_minor: vk_wire::PROTOCOL_MINOR,
        build: "3.0.0-dev".into(),
        epoch: "w1".into(),
    }
}

fn command(action: command::Action) -> Command {
    Command {
        id: "s2".into(),
        expected_revision: 8,
        action: Some(action),
    }
}

fn failure() -> Failure {
    Failure {
        code: ErrorCode::PortBusy.into(),
        retryable: true,
        field: "port".into(),
        last_revision: 8,
        detail: "port 443 is in use".into(),
    }
}

fn snapshot() -> Snapshot {
    Snapshot {
        portable: false,
        epoch: "w1".into(),
        seq: 6,
        revision: 9,
        phase: Phase::Running.into(),
        services: vec![Service::Discord.into(), Service::Roblox.into()],
        routes: Some(routes()),
        startup: Startup::Automatic.into(),
        bridge: BridgeState::On.into(),
        applied: Some(settings()),
        problem: Some(port_problem()),
        actions: Some(actions()),
        active_operation: "op9".into(),
        unknown_facts: vec!["service".into(), "hosts".into()],
        latest_event: String::new(),
        setup_unfinished: false,
    }
}

fn routes() -> Routes {
    Routes {
        hosts: true,
        dns_rule: true,
        system_dns_cloudflare: true,
    }
}

fn settings() -> Settings {
    Settings {
        mode: "auto".into(),
        learned_method: "split".into(),
        dns: "cloudflare".into(),
        bridge: true,
        tray: true,
        manual_connect: false,
        problems_only_log: true,
    }
}

fn conflicts() -> Conflicts {
    Conflicts {
        names: vec!["first".into(), "second".into()],
    }
}

fn port_problem() -> Problem {
    Problem {
        kind: Some(problem::Kind::PortOwner("nginx".into())),
    }
}

fn actions() -> AvailableActions {
    AvailableActions {
        setup: SetupAction::Repair.into(),
        can_start: true,
        can_stop: true,
        can_remove: true,
        can_fix_discord: true,
        can_apply: false,
    }
}

fn cancel() -> Cancel {
    Cancel {
        operation_id: "op9".into(),
    }
}

fn accepted() -> Accepted {
    Accepted {
        operation_id: "op9".into(),
    }
}

fn reply(result: reply::Result) -> Reply {
    Reply {
        command_id: "s2".into(),
        result: Some(result),
    }
}

fn event(payload: event::Payload) -> Event {
    Event {
        epoch: "w1".into(),
        seq: 5,
        operation_id: "op9".into(),
        payload: Some(payload),
    }
}

#[test]
fn every_message_round_trips() {
    round_trip(hello());

    round_trip(RefreshStatus {});
    round_trip(Start {});
    round_trip(Stop {});
    round_trip(cancel());
    round_trip(command(command::Action::RefreshStatus(RefreshStatus {})));
    round_trip(command(command::Action::Start(Start {})));
    round_trip(command(command::Action::Stop(Stop {})));
    round_trip(command(command::Action::Cancel(cancel())));

    round_trip(accepted());
    round_trip(failure());
    round_trip(reply(reply::Result::Snapshot(snapshot())));
    round_trip(reply(reply::Result::Accepted(accepted())));
    round_trip(reply(reply::Result::Failure(failure())));

    round_trip(event(event::Payload::Progress(Phase::Starting.into())));
    round_trip(event(event::Payload::Confirmed(Box::new(snapshot()))));
    round_trip(event(event::Payload::Failed(failure())));

    round_trip(snapshot());
    round_trip(routes());
    round_trip(settings());
    round_trip(conflicts());
    round_trip(port_problem());
    round_trip(Problem {
        kind: Some(problem::Kind::Conflicts(conflicts())),
    });
    round_trip(actions());

    // The fields above stay at their defaults so the golden bytes do not move.
    round_trip(Snapshot {
        latest_event: "12:00  Proxy ready".into(),
        actions: Some(AvailableActions {
            can_apply: true,
            ..actions()
        }),
        ..snapshot()
    });
    let draft = catalog().defaults.unwrap();
    for action in [
        command::Action::GetCatalog(GetCatalog {}),
        command::Action::EvaluateDraft(EvaluateDraft {
            draft: Some(draft.clone()),
        }),
        command::Action::Apply(Apply {
            draft: Some(draft),
            restart_apps: true,
        }),
        command::Action::Remove(Remove {}),
        command::Action::Answer(Answer {
            operation_id: "op9".into(),
            question_id: "q1".into(),
            choice: Choice::Stop.into(),
        }),
        command::Action::Diagnose(Diagnose {
            services: vec![1],
            system: false,
        }),
        command::Action::FixDiscord(FixDiscord {}),
        command::Action::SetSystemDns(SetSystemDns { cloudflare: true }),
        command::Action::ReadLog(ReadLog { issues_only: true }),
        command::Action::ClearLog(ClearLog {}),
        command::Action::GetReport(GetReport {
            kind: ReportKind::Discord.into(),
        }),
        command::Action::CheckUpdate(CheckUpdate {}),
    ] {
        round_trip(command(action));
    }
    let line = vk_wire::to_line("12:00:00", "[!] lost");
    for result in [
        reply::Result::Catalog(catalog()),
        reply::Result::Draft(DraftState {
            changed: vec!["dns".into()],
            ..Default::default()
        }),
        reply::Result::Log(LogView {
            rows: vec![line.clone()],
            summary: "one".into(),
        }),
        reply::Result::Report("text".into()),
        reply::Result::NewerRelease("v3.1".into()),
    ] {
        round_trip(reply(result));
    }
    for payload in [
        event::Payload::Line(line),
        event::Payload::Question(Question {
            id: "q1".into(),
            kind: QuestionKind::Conflicts.into(),
            names: vec!["winws".into()],
        }),
        event::Payload::Finished(Finished { code: 4 }),
    ] {
        round_trip(event(payload));
    }
}

// app/test/contract_test.dart checks the same file, which proves that both languages agree.
#[test]
fn messages_match_the_golden_bytes() {
    let hex = |bytes: Vec<u8>| -> String { bytes.iter().map(|b| format!("{b:02x}")).collect() };
    let actual = [
        ("hello", hello().encode_to_vec()),
        (
            "command",
            command(command::Action::Start(Start {})).encode_to_vec(),
        ),
        (
            "reply",
            reply(reply::Result::Snapshot(snapshot())).encode_to_vec(),
        ),
        (
            "event",
            event(event::Payload::Failed(failure())).encode_to_vec(),
        ),
        // The real one, so Dart can compare the choices it offers.
        ("catalog", catalog().encode_to_vec()),
    ]
    .map(|(name, bytes)| format!("{name} {}", hex(bytes)));
    let golden: Vec<_> = include_str!("golden.txt").lines().collect();
    assert_eq!(actual.as_slice(), golden, "{}", actual.join("\n"));
}

// Dart writes a zero that was set explicitly. Rust leaves it out.
#[test]
fn explicit_zero_revision_is_accepted() {
    let refresh = decode_command(&[0x0a, 0x02, b's', b'1', 0x10, 0x00, 0x52, 0x00]).unwrap();
    assert_eq!(refresh.expected_revision, 0);
    assert_eq!(
        refresh.action,
        Some(command::Action::RefreshStatus(RefreshStatus {}))
    );
}

fn rejection(bytes: &[u8]) -> (String, String) {
    let reply = *decode_command(bytes).unwrap_err();
    let Some(reply::Result::Failure(failure)) = reply.result else {
        panic!("expected a failure for {bytes:02x?}");
    };
    assert_eq!(failure.code(), ErrorCode::MalformedRequest, "{bytes:02x?}");
    (reply.command_id, failure.field)
}

#[test]
fn bad_commands_name_the_field_and_keep_a_known_id() {
    let no_id = Command {
        id: String::new(),
        ..command(command::Action::Stop(Stop {}))
    };
    let no_action = Command {
        action: None,
        ..command(command::Action::Stop(Stop {}))
    };
    // Field 99 stands for an action this build does not know.
    let unknown_action = [no_action.encode_to_vec(), vec![0x9a, 0x06, 0x00]].concat();
    let cases = [
        ("", "frame", vec![0xff; 8]),
        ("", "frame", vec![0x0a, 0x02, 0xff, 0xff]),
        ("", "id", vec![]),
        ("", "id", no_id.encode_to_vec()),
        ("s2", "action", no_action.encode_to_vec()),
        ("s2", "action", unknown_action),
    ];
    for (id, field, bytes) in cases {
        assert_eq!(rejection(&bytes), (id.into(), field.into()), "{bytes:02x?}");
    }
}

#[test]
fn frame_limit_is_inclusive() {
    let sized = |padding: usize| {
        let operation_id = "a".repeat(padding);
        command(command::Action::Cancel(Cancel { operation_id })).encode_to_vec()
    };
    // The id, the revision and the two nested tags with their lengths take 14 bytes.
    let largest = sized(MAX_FRAME_BYTES - 14);
    assert_eq!(largest.len(), MAX_FRAME_BYTES);
    assert!(decode_command(&largest).is_ok());

    let too_large = sized(MAX_FRAME_BYTES - 13);
    assert_eq!(rejection(&too_large), (String::new(), "frame".into()));
}

#[test]
fn command_id_limit_is_inclusive_and_never_echoes_a_long_id() {
    let with_id = |id: String| {
        Command {
            id,
            ..command(command::Action::Start(Start {}))
        }
        .encode_to_vec()
    };
    assert!(decode_command(&with_id("a".repeat(MAX_COMMAND_ID_BYTES))).is_ok());
    // Bytes, not characters: 33 two-byte characters are too long.
    for id in ["a".repeat(MAX_COMMAND_ID_BYTES + 1), "é".repeat(33)] {
        assert_eq!(rejection(&with_id(id)), (String::new(), "id".into()));
    }
}

#[test]
fn damaged_bytes_never_panic() {
    let decode_all = |bytes: &[u8]| {
        let _ = decode_command(bytes);
        let _ = Hello::decode(bytes);
        let _ = Reply::decode(bytes);
        let _ = Event::decode(bytes);
    };
    let samples = [
        command(command::Action::Cancel(cancel())).encode_to_vec(),
        reply(reply::Result::Snapshot(snapshot())).encode_to_vec(),
        event(event::Payload::Failed(failure())).encode_to_vec(),
    ];
    for sample in samples {
        for index in 0..sample.len() {
            decode_all(&sample[..index]);
            let mut damaged = sample.clone();
            for value in 0..=u8::MAX {
                damaged[index] = value;
                decode_all(&damaged);
            }
        }
    }
}
