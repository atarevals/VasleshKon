use vk_core::{
    services::Service,
    status::{
        AppliedSettings, AvailableActions, BridgeState, Phase, Problem, Routes, SetupAction,
        Startup, Status,
    },
};

use crate::v1;

// Structs are taken apart and enums matched in full, so a core addition fails to compile here.

/// Pass an empty `active_operation` when nothing is running. The state owner fills
/// `latest_event` and `portable`, and sets `can_apply` when it can change the machine.
pub fn to_snapshot(
    status: Status,
    epoch: &str,
    seq: u64,
    revision: u64,
    active_operation: &str,
) -> v1::Snapshot {
    let Status {
        phase,
        services,
        routes,
        startup,
        bridge,
        applied,
        problem,
        actions,
        unknown_facts,
        setup_unfinished,
    } = status;
    v1::Snapshot {
        epoch: epoch.into(),
        seq,
        revision,
        phase: to_phase(phase).into(),
        services: services
            .into_iter()
            .map(|service| to_service(service).into())
            .collect(),
        routes: Some(to_routes(routes)),
        startup: to_startup(startup).into(),
        bridge: to_bridge(bridge).into(),
        applied: applied.map(to_settings),
        problem: problem.map(to_problem),
        actions: Some(to_actions(actions)),
        active_operation: active_operation.into(),
        unknown_facts: unknown_facts.into_iter().map(Into::into).collect(),
        latest_event: String::new(),
        // A running setup leaves the same traces on disk as an interrupted one.
        setup_unfinished: setup_unfinished && active_operation.is_empty(),
        portable: false,
    }
}

fn to_phase(phase: Phase) -> v1::Phase {
    match phase {
        Phase::Unknown => v1::Phase::Unknown,
        Phase::NotInstalled => v1::Phase::NotInstalled,
        Phase::RepairNeeded => v1::Phase::RepairNeeded,
        Phase::Stopped => v1::Phase::Stopped,
        Phase::Running => v1::Phase::Running,
    }
}

pub(crate) fn to_service(service: Service) -> v1::Service {
    match service {
        Service::Discord => v1::Service::Discord,
        Service::Roblox => v1::Service::Roblox,
        Service::Wattpad => v1::Service::Wattpad,
        Service::YouTube => v1::Service::Youtube,
        Service::Kick => v1::Service::Kick,
        Service::Twitch => v1::Service::Twitch,
        Service::FiveM => v1::Service::Fivem,
    }
}

fn to_startup(startup: Startup) -> v1::Startup {
    match startup {
        Startup::Unknown => v1::Startup::Unknown,
        Startup::Absent => v1::Startup::Absent,
        Startup::Automatic => v1::Startup::Automatic,
        Startup::Manual => v1::Startup::Manual,
        Startup::NeedsRepair => v1::Startup::NeedsRepair,
    }
}

fn to_bridge(bridge: Option<BridgeState>) -> v1::BridgeState {
    match bridge {
        None => v1::BridgeState::Unknown,
        Some(BridgeState::NotApplicable) => v1::BridgeState::NotApplicable,
        Some(BridgeState::On) => v1::BridgeState::On,
        Some(BridgeState::OffInSettings) => v1::BridgeState::OffInSettings,
        Some(BridgeState::Stopped) => v1::BridgeState::Stopped,
    }
}

fn to_setup(setup: Option<SetupAction>) -> v1::SetupAction {
    match setup {
        None => v1::SetupAction::Unspecified,
        Some(SetupAction::Install) => v1::SetupAction::Install,
        Some(SetupAction::Repair) => v1::SetupAction::Repair,
    }
}

fn to_routes(routes: Routes) -> v1::Routes {
    let Routes {
        hosts,
        dns_rule,
        system_dns_cloudflare,
    } = routes;
    v1::Routes {
        hosts,
        dns_rule,
        system_dns_cloudflare,
    }
}

fn to_settings(applied: AppliedSettings) -> v1::Settings {
    let AppliedSettings {
        mode,
        learned_method,
        dns,
        bridge,
        tray,
        manual_connect,
        problems_only_log,
    } = applied;
    v1::Settings {
        mode,
        learned_method,
        dns,
        bridge,
        tray,
        manual_connect,
        problems_only_log,
    }
}

fn to_problem(problem: Problem) -> v1::Problem {
    let kind = match problem {
        Problem::Conflicts(names) => v1::problem::Kind::Conflicts(v1::Conflicts { names }),
        Problem::PortOwner(owner) => v1::problem::Kind::PortOwner(owner),
    };
    v1::Problem { kind: Some(kind) }
}

fn to_actions(actions: AvailableActions) -> v1::AvailableActions {
    let AvailableActions {
        setup,
        can_start,
        can_stop,
        can_remove,
        can_fix_discord,
    } = actions;
    v1::AvailableActions {
        setup: to_setup(setup).into(),
        can_start,
        can_stop,
        can_remove,
        can_fix_discord,
        can_apply: false,
    }
}
