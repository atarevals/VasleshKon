use vk_core::config::{Dns, Mode, ServiceConfig};
use vk_core::draft::*;
use vk_core::services::Service;
use vk_core::status::{AppliedSettings, AvailableActions, Phase, Routes, Startup, Status};

const DISCORD_ROBLOX: [Service; 2] = [Service::Discord, Service::Roblox];

fn status(phase: Phase) -> Status {
    let installed = matches!(phase, Phase::Running | Phase::Stopped);
    Status {
        phase,
        services: if installed {
            DISCORD_ROBLOX.to_vec()
        } else {
            vec![]
        },
        routes: Routes {
            hosts: installed,
            dns_rule: false,
            system_dns_cloudflare: false,
        },
        startup: Startup::Unknown,
        bridge: None,
        applied: Some(AppliedSettings {
            mode: "auto".into(),
            learned_method: String::new(),
            dns: "auto".into(),
            bridge: true,
            tray: true,
            manual_connect: false,
            problems_only_log: false,
        }),
        problem: None,
        actions: AvailableActions {
            setup: None,
            can_start: false,
            can_stop: false,
            can_remove: false,
            can_fix_discord: false,
        },
        unknown_facts: vec![],
        setup_unfinished: false,
    }
}

fn changed_by(change: impl FnOnce(&mut Draft)) -> DraftState {
    let mut draft = Draft::default();
    change(&mut draft);
    evaluate(&draft, &status(Phase::Running))
}

#[test]
fn the_defaults_are_those_of_a_fresh_config() {
    let draft = Draft::default();
    let config = ServiceConfig::default();
    assert_eq!(draft.services, DISCORD_ROBLOX);
    assert_eq!(Mode::from_name(&draft.mode), Some(config.mode));
    assert_eq!(Dns::from_name(&draft.dns), Some(config.dns));
    assert!(draft.bridge && draft.tray && !draft.problems_only_log);
}

#[test]
fn the_button_follows_the_phase() {
    for (phase, setup, problem) in [
        (Phase::NotInstalled, Some(Setup::Install), None),
        (Phase::RepairNeeded, Some(Setup::Repair), None),
        (Phase::Stopped, Some(Setup::Repair), None),
        (Phase::Running, Some(Setup::Repair), None),
        (Phase::Unknown, None, Some(Problem::UnreadableState)),
    ] {
        let state = evaluate(&Draft::default(), &status(phase));
        assert_eq!((state.setup, state.problem), (setup, problem), "{phase:?}");
    }
}

#[test]
fn nothing_has_changed_until_something_is_installed() {
    let draft = Draft {
        services: vec![Service::Wattpad],
        tray: false,
        ..Draft::default()
    };
    for phase in [Phase::NotInstalled, Phase::RepairNeeded, Phase::Unknown] {
        assert!(
            evaluate(&draft, &status(phase)).changed.is_empty(),
            "{phase:?}"
        );
    }
}

#[test]
fn other_services_turn_the_button_into_apply() {
    let state = changed_by(|d| d.services = vec![Service::Discord]);
    assert_eq!(state.setup, Some(Setup::Apply));
    assert_eq!(state.changed, ["services"]);
    let state = changed_by(|d| d.services.push(Service::Wattpad));
    assert_eq!(state.setup, Some(Setup::Apply));
}

#[test]
fn stricter_than_original_saved_order_alone_is_not_a_change() {
    let mut saved = status(Phase::Running);
    saved.services = vec![Service::Roblox, Service::Discord];
    let state = evaluate(&Draft::default(), &saved);
    assert!(state.changed.is_empty(), "{:?}", state.changed);
    assert_eq!(state.setup, Some(Setup::Repair));
}

type Change = fn(&mut Draft);

#[test]
fn each_setting_is_named_and_leaves_the_button_alone() {
    let changes: [(&str, Change); 6] = [
        ("mode", |d| d.mode = "split2".into()),
        ("dns", |d| d.dns = "quad9".into()),
        ("bridge", |d| d.bridge = false),
        ("tray", |d| d.tray = false),
        ("manual_connect", |d| d.manual_connect = true),
        ("problems_only_log", |d| d.problems_only_log = true),
    ];
    for (field, change) in changes {
        let state = changed_by(change);
        assert_eq!(state.changed, [field]);
        assert_eq!(state.setup, Some(Setup::Repair), "{field}");
    }
}

#[test]
fn only_tray_and_log_changes_leave_discord_running() {
    let restarts = |change: fn(&mut Draft)| changed_by(change).restarts_discord;
    // A plain repair restarts it, as does any change that matters.
    assert!(restarts(|_| {}));
    assert!(restarts(|d| d.dns = "google".into()));
    assert!(restarts(|d| {
        d.tray = false;
        d.bridge = false;
    }));
    assert!(!restarts(|d| d.tray = false));
    assert!(!restarts(|d| {
        d.tray = false;
        d.problems_only_log = true;
    }));
    // As the original: only a chosen Discord is restarted, not one being removed.
    assert!(!restarts(|d| d.services = vec![Service::Roblox]));
    let fresh = evaluate(&Draft::default(), &status(Phase::NotInstalled));
    assert!(fresh.restarts_discord);
}

#[test]
fn a_draft_that_cannot_be_applied_says_why() {
    let none = changed_by(|d| d.services.clear());
    assert_eq!(none.problem, Some(Problem::NoService));
    assert!(!none.restarts_discord);
    for change in [
        (|d: &mut Draft| d.mode = "faster".into()) as fn(&mut Draft),
        |d| d.dns = "AUTO".into(),
    ] {
        assert_eq!(changed_by(change).problem, Some(Problem::UnknownChoice));
    }
    let mut unread = status(Phase::Running);
    unread.applied = None;
    let state = evaluate(&Draft::default(), &unread);
    assert_eq!(state.problem, Some(Problem::UnreadableConfig));
}
