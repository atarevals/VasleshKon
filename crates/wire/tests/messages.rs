use vk_core::{
    draft::{DraftState, Problem, Setup},
    log::{Row, view},
    preflight::{Conflict, PortOwner, Step, Target},
    services::Service,
};
use vk_wire::{catalog, from_draft, to_draft_state, to_line, to_log_view, to_question, v1::*};

#[test]
fn the_catalog_lists_every_choice_in_order() {
    let catalog = catalog();
    assert_eq!(catalog.services, [1, 2, 3, 4, 5, 6, 7]);
    assert_eq!(catalog.modes.len(), 20);
    assert_eq!(catalog.modes[..2], ["auto", "splitsni"]);
    assert_eq!(
        catalog.dns,
        ["auto", "cloudflare", "google", "adguard", "quad9"]
    );
    let defaults = catalog.defaults.unwrap();
    assert_eq!(defaults.services, [1, 2]);
    assert_eq!((defaults.mode.as_str(), defaults.tray), ("auto", true));
}

#[test]
fn a_draft_names_only_known_services() {
    let mut draft = catalog().defaults.unwrap();
    draft.services = vec![2, 1, 2];
    let core = from_draft(draft.clone()).unwrap();
    assert_eq!(core.services, [Service::Roblox, Service::Discord]);
    for bad in [0, 8, -1] {
        draft.services = vec![1, bad];
        assert_eq!(from_draft(draft.clone()), None, "{bad}");
    }
}

#[test]
fn draft_state_keeps_every_answer() {
    for (problem, code) in [
        (None, ErrorCode::Unspecified),
        (Some(Problem::NoService), ErrorCode::InvalidSelection),
        (Some(Problem::UnknownChoice), ErrorCode::InvalidSelection),
        (
            Some(Problem::UnreadableState),
            ErrorCode::ServiceUnavailable,
        ),
        (Some(Problem::UnreadableConfig), ErrorCode::ConfigInvalid),
    ] {
        let state = DraftState {
            problem,
            setup: Some(Setup::Apply),
            changed: vec!["dns"],
            restarts_discord: true,
        };
        let wire = to_draft_state(state);
        assert_eq!(wire.problem(), code);
        assert_eq!(wire.setup(), SetupAction::Apply);
        assert_eq!(
            (wire.changed, wire.restarts_discord),
            (vec!["dns".into()], true)
        );
    }
}

#[test]
fn a_marker_becomes_the_severity() {
    for (text, severity, shown) in [
        ("[+] done", Severity::Good, "done"),
        ("[i] note", Severity::Info, "note"),
        ("[!] broken", Severity::Bad, "broken"),
        ("# Recent issues", Severity::Heading, "Recent issues"),
        ("    indented", Severity::Info, "    indented"),
        ("[+]joined", Severity::Info, "[+]joined"),
    ] {
        let line = to_line("12:00:00", text);
        assert_eq!(
            (line.severity(), line.text.as_str()),
            (severity, shown),
            "{text}"
        );
        assert_eq!(line.time, "12:00:00");
    }
    let rows = [Row {
        time: "01:02:03".into(),
        text: "[!] lost".into(),
    }];
    let log = to_log_view(view(&rows, false));
    assert_eq!(log.rows, [to_line("01:02:03", "[!] lost")]);
    assert!(log.summary.contains("1 issue"));
}

#[test]
fn a_question_names_exactly_what_a_yes_would_stop() {
    let conflict = |name: &str, target: bool| Conflict {
        name: name.into(),
        target: target.then(|| Target::Service { name: name.into() }),
    };
    let step = Step::AskConflicts(vec![
        conflict("winws", true),
        conflict("winws", true),
        conflict("zapret", false),
    ]);
    let question = to_question("q1", &step).unwrap();
    assert_eq!(question.kind(), QuestionKind::Conflicts);
    assert_eq!(
        (question.id.as_str(), question.names),
        ("q1", vec!["winws".into()])
    );

    let mut owner = PortOwner {
        name: "svchost".into(),
        label: "svchost (PID 9) · service: Web".into(),
        service: Some("Web".into()),
        target: Target::Service {
            name: "W3SVC".into(),
        },
    };
    let question = to_question("q2", &Step::AskPort(owner.clone())).unwrap();
    assert_eq!(question.kind(), QuestionKind::PortService);
    assert_eq!(question.names, ["Web"]);
    owner.service = None;
    owner.name = "nginx".into();
    let question = to_question("q3", &Step::AskPort(owner)).unwrap();
    assert_eq!(question.kind(), QuestionKind::PortProgram);
    assert_eq!(question.names, ["nginx"]);
    assert_eq!(to_question("q4", &Step::Go), None);
}
