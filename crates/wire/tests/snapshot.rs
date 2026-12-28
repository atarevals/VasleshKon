use vk_core::{services::Service, status::*};
use vk_wire::{to_snapshot, v1};

fn status() -> Status {
    Status {
        phase: Phase::Unknown,
        services: vec![],
        routes: Routes {
            hosts: false,
            dns_rule: false,
            system_dns_cloudflare: false,
        },
        startup: Startup::Unknown,
        bridge: None,
        applied: None,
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

fn map(status: Status) -> v1::Snapshot {
    to_snapshot(status, "w1", 6, 9, "op9")
}

#[test]
fn unknown_values_stay_distinct_from_known_ones() {
    let snapshot = map(status());
    assert_eq!(snapshot.phase(), v1::Phase::Unknown);
    assert_eq!(snapshot.bridge(), v1::BridgeState::Unknown);
    assert_eq!(
        snapshot.actions.unwrap().setup(),
        v1::SetupAction::Unspecified
    );
    assert_eq!(snapshot.applied, None);
    assert_eq!(snapshot.problem, None);
}

#[test]
fn every_enum_variant_maps() {
    for (core, wire) in [
        (Phase::Unknown, v1::Phase::Unknown),
        (Phase::NotInstalled, v1::Phase::NotInstalled),
        (Phase::RepairNeeded, v1::Phase::RepairNeeded),
        (Phase::Stopped, v1::Phase::Stopped),
        (Phase::Running, v1::Phase::Running),
    ] {
        let snapshot = map(Status {
            phase: core,
            ..status()
        });
        assert_eq!(snapshot.phase(), wire);
    }
    for (core, wire) in [
        (Startup::Unknown, v1::Startup::Unknown),
        (Startup::Absent, v1::Startup::Absent),
        (Startup::Automatic, v1::Startup::Automatic),
        (Startup::Manual, v1::Startup::Manual),
        (Startup::NeedsRepair, v1::Startup::NeedsRepair),
    ] {
        let snapshot = map(Status {
            startup: core,
            ..status()
        });
        assert_eq!(snapshot.startup(), wire);
    }
    for (core, wire) in [
        (None, v1::BridgeState::Unknown),
        (
            Some(BridgeState::NotApplicable),
            v1::BridgeState::NotApplicable,
        ),
        (Some(BridgeState::On), v1::BridgeState::On),
        (
            Some(BridgeState::OffInSettings),
            v1::BridgeState::OffInSettings,
        ),
        (Some(BridgeState::Stopped), v1::BridgeState::Stopped),
    ] {
        let snapshot = map(Status {
            bridge: core,
            ..status()
        });
        assert_eq!(snapshot.bridge(), wire);
    }
    for (core, wire) in [
        (None, v1::SetupAction::Unspecified),
        (Some(SetupAction::Install), v1::SetupAction::Install),
        (Some(SetupAction::Repair), v1::SetupAction::Repair),
    ] {
        let mut status = status();
        status.actions.setup = core;
        assert_eq!(map(status).actions.unwrap().setup(), wire);
    }
    for (core, wire) in [
        (
            Problem::Conflicts(vec!["zapret".into(), "winws".into()]),
            v1::problem::Kind::Conflicts(v1::Conflicts {
                names: vec!["zapret".into(), "winws".into()],
            }),
        ),
        (
            Problem::PortOwner("nginx (PID 4120)".into()),
            v1::problem::Kind::PortOwner("nginx (PID 4120)".into()),
        ),
    ] {
        let snapshot = map(Status {
            problem: Some(core),
            ..status()
        });
        assert_eq!(snapshot.problem.unwrap().kind, Some(wire));
    }
    let snapshot = map(Status {
        services: Service::ALL.to_vec(),
        ..status()
    });
    assert_eq!(
        snapshot.services().collect::<Vec<_>>(),
        [
            v1::Service::Discord,
            v1::Service::Roblox,
            v1::Service::Wattpad,
            v1::Service::Youtube,
            v1::Service::Kick,
            v1::Service::Twitch,
            v1::Service::Fivem
        ]
    );
}

#[test]
fn plain_fields_keep_their_place() {
    let snapshot = map(Status {
        applied: Some(AppliedSettings {
            mode: "auto".into(),
            learned_method: "split2".into(),
            dns: "quad9".into(),
            bridge: false,
            tray: false,
            manual_connect: false,
            problems_only_log: false,
        }),
        unknown_facts: vec!["service", "hosts"],
        ..status()
    });
    assert_eq!(
        (snapshot.epoch.as_str(), snapshot.seq, snapshot.revision),
        ("w1", 6, 9)
    );
    assert_eq!(snapshot.active_operation, "op9");
    assert_eq!(snapshot.unknown_facts, ["service", "hosts"]);
    let applied = snapshot.applied.unwrap();
    assert_eq!(
        [applied.mode, applied.learned_method, applied.dns],
        ["auto", "split2", "quad9"]
    );

    // One flag at a time, so two swapped flags cannot cancel out.
    for on in 0..10 {
        let flag = |index| index == on;
        let snapshot = map(Status {
            routes: Routes {
                hosts: flag(0),
                dns_rule: flag(1),
                system_dns_cloudflare: flag(2),
            },
            applied: Some(AppliedSettings {
                mode: String::new(),
                learned_method: String::new(),
                dns: String::new(),
                bridge: flag(3),
                tray: flag(4),
                manual_connect: false,
                problems_only_log: flag(5),
            }),
            actions: AvailableActions {
                setup: None,
                can_start: flag(6),
                can_stop: flag(7),
                can_remove: flag(8),
                can_fix_discord: flag(9),
            },
            ..status()
        });
        let (routes, applied, actions) = (
            snapshot.routes.unwrap(),
            snapshot.applied.unwrap(),
            snapshot.actions.unwrap(),
        );
        let flags = [
            routes.hosts,
            routes.dns_rule,
            routes.system_dns_cloudflare,
            applied.bridge,
            applied.tray,
            applied.problems_only_log,
            actions.can_start,
            actions.can_stop,
            actions.can_remove,
            actions.can_fix_discord,
        ];
        assert_eq!(flags, std::array::from_fn(flag));
    }
}

#[test]
fn an_unfinished_setup_is_not_reported_while_an_operation_runs() {
    let unfinished = || Status {
        setup_unfinished: true,
        ..status()
    };
    assert!(to_snapshot(unfinished(), "w1", 1, 1, "").setup_unfinished);
    assert!(!to_snapshot(unfinished(), "w1", 1, 1, "op9").setup_unfinished);
    assert!(!to_snapshot(status(), "w1", 1, 1, "").setup_unfinished);
}
