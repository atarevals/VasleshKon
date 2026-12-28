//! What the user's choices would do, compared with what is installed (B-006).

use crate::config::{Dns, Mode, ServiceConfig};
use crate::services::Service;
use crate::status::{Phase, Status};

/// The choices on screen. `mode` and `dns` are the names used in `service.conf`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Draft {
    pub services: Vec<Service>,
    pub mode: String,
    pub dns: String,
    pub bridge: bool,
    pub tray: bool,
    pub manual_connect: bool,
    pub problems_only_log: bool,
}

impl Default for Draft {
    /// What a fresh install offers.
    fn default() -> Self {
        let config = ServiceConfig::default();
        Self {
            services: config.services,
            mode: config.mode.name().into(),
            dns: config.dns.name().into(),
            bridge: config.bridge,
            tray: config.tray,
            manual_connect: config.manual_connect,
            problems_only_log: false,
        }
    }
}

/// What the main setup button would do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setup {
    Install,
    Repair,
    /// The chosen services differ from the installed ones.
    Apply,
}

/// Why the draft cannot be applied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    NoService,
    UnknownChoice,
    /// The machine could not be read well enough to say what is installed.
    UnreadableState,
    UnreadableConfig,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DraftState {
    pub problem: Option<Problem>,
    /// `None` while the state is unknown.
    pub setup: Option<Setup>,
    /// Draft fields that differ from the installation. Empty when nothing is installed.
    pub changed: Vec<&'static str>,
    pub restarts_discord: bool,
}

pub fn evaluate(draft: &Draft, status: &Status) -> DraftState {
    let installed = matches!(status.phase, Phase::Running | Phase::Stopped);
    let mut changed = Vec::new();
    if let Some(saved) = status.applied.as_ref().filter(|_| installed) {
        let chosen = |service| draft.services.contains(service);
        let kept = |service| status.services.contains(service);
        // As sets: the order services were saved in says nothing about what runs.
        let services = !draft.services.iter().all(kept) || !status.services.iter().all(chosen);
        // The original compares the saved text without regard to case.
        for (field, differs) in [
            ("services", services),
            ("mode", !draft.mode.eq_ignore_ascii_case(&saved.mode)),
            ("dns", !draft.dns.eq_ignore_ascii_case(&saved.dns)),
            ("bridge", draft.bridge != saved.bridge),
            ("tray", draft.tray != saved.tray),
            (
                "manual_connect",
                draft.manual_connect != saved.manual_connect,
            ),
            (
                "problems_only_log",
                draft.problems_only_log != saved.problems_only_log,
            ),
        ] {
            if differs {
                changed.push(field);
            }
        }
    }

    let problem = if draft.services.is_empty() {
        Some(Problem::NoService)
    } else if Mode::from_name(&draft.mode).is_none() || Dns::from_name(&draft.dns).is_none() {
        Some(Problem::UnknownChoice)
    } else if status.phase == Phase::Unknown {
        Some(Problem::UnreadableState)
    } else if installed && status.applied.is_none() {
        Some(Problem::UnreadableConfig)
    } else {
        None
    };
    let setup = match status.phase {
        Phase::Unknown => None,
        Phase::NotInstalled => Some(Setup::Install),
        Phase::RepairNeeded => Some(Setup::Repair),
        Phase::Stopped | Phase::Running if changed.contains(&"services") => Some(Setup::Apply),
        Phase::Stopped | Phase::Running => Some(Setup::Repair),
    };
    // Tray and logging alone leave the apps running, as `-NoAppRestart` did.
    let quiet = !changed.is_empty()
        && changed
            .iter()
            .all(|field| matches!(*field, "tray" | "manual_connect" | "problems_only_log"));
    DraftState {
        problem,
        setup,
        restarts_discord: problem.is_none() && !quiet && draft.services.contains(&Service::Discord),
        changed,
    }
}
