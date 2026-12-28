//! What the tray icon says, offers and repairs (B-009).

use crate::config::ServiceConfig;
use crate::services::Service;

pub const TOOLTIP: &str = "VasleshKon";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceState {
    Running,
    /// Installed and in any state but running.
    Stopped,
    /// Not installed, or it cannot be asked.
    Unavailable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Open,
    Advanced,
    /// Let the main window confirm and stop the service before leaving.
    Exit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item {
    pub text: &'static str,
    /// `None` for the status line, which cannot be chosen.
    pub command: Option<Command>,
}

/// The menu, top to bottom.
pub fn menu(state: ServiceState) -> [Item; 4] {
    let status = match state {
        ServiceState::Running => "Service running",
        ServiceState::Stopped => "Service stopped",
        ServiceState::Unavailable => "Service status unavailable",
    };
    [
        (status, None),
        ("Open VasleshKon", Some(Command::Open)),
        ("Advanced settings", Some(Command::Advanced)),
        ("Exit", Some(Command::Exit)),
    ]
    .map(|(text, command)| Item { text, command })
}

/// Whether to put our launcher line back where Discord has none. The caller still has to see
/// that the bridge is listening.
pub fn repairs(state: ServiceState, config: Option<&ServiceConfig>) -> bool {
    state == ServiceState::Running
        && config.is_some_and(|config| config.bridge && config.services.contains(&Service::Discord))
}
