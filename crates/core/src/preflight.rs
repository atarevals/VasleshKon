//! What setup and start check before they touch anything. Pure: the caller prints the lines,
//! asks the questions, does the stopping and reads the facts again before every call.
//!
//! The original also refused a restricted PowerShell language mode. A compiled program has no
//! such mode, so there is no check for it here (decision D1).

use std::fmt;

use crate::status::{
    Conflicting, Fact, Facts, conflicting, port_blocker, port_services, process_label,
};

pub const CONFLICT_QUESTION: &str = "    Stop them now and disable automatic startup? (Y/N)";

const PROTECTED: [&str; 9] = [
    "System", "Idle", "svchost", "lsass", "services", "wininit", "winlogon", "csrss", "smss",
];

/// How often, and how far apart, to look for a free port after stopping its owner.
pub const PORT_CHECKS: u32 = 20;
pub const PORT_CHECK_MILLIS: u64 = 250;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Version {
    pub major: u32,
    pub minor: u32,
    pub build: u32,
    pub revision: u32,
}

impl Version {
    /// Windows 10 version 1809 or later.
    pub fn is_supported(self) -> bool {
        self.major >= 10 && self.build >= 17763
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            major,
            minor,
            build,
            revision,
        } = self;
        write!(f, "{major}.{minor}.{build}.{revision}")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    Install,
    /// Only the port is checked.
    Start,
}

/// `-NoPrompt`, `-StopConflicts` and `-FreePort`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Flags {
    pub no_prompt: bool,
    pub stop_conflicts: bool,
    pub free_port: bool,
}

/// A printed line: `[+]`, `[i]` or `[!]` in the original.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    Ok(String),
    Info(String),
    Bad(String),
}

/// Exactly what may be stopped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// Check the start time again before ending the process: ids are reused.
    Process {
        pid: u32,
        started: u64,
    },
    Service {
        name: String,
    },
    Driver {
        name: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conflict {
    pub name: String,
    /// `None` when a program cannot be told apart from a later one, so it is left running.
    pub target: Option<Target>,
}

impl Conflict {
    /// After stopping it. A service is also set to disabled.
    pub fn stopped(&self) -> Line {
        Line::Ok(format!("Stopped {}.", self.name))
    }

    pub fn not_stopped(&self, error: &str) -> Line {
        Line::Bad(format!("Could not stop {}: {error}", self.name))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortOwner {
    pub name: String,
    pub label: String,
    /// Set for a service: its display name.
    pub service: Option<String>,
    /// A service or a process, never a driver.
    pub target: Target,
}

impl PortOwner {
    pub fn question(&self) -> &'static str {
        match self.service {
            Some(_) => "    Stop this service and disable automatic startup? (Y/N)",
            None => "    Close this program? (Y/N)",
        }
    }

    /// After stopping it. A service that starts automatically is also set to manual.
    pub fn stopped(&self) -> Vec<Line> {
        match &self.service {
            Some(service) => vec![Line::Ok(format!(
                "Stopped {service} and disabled automatic startup. You can restart it from \
                 Windows Services."
            ))],
            None => vec![
                Line::Ok(format!("Closed {}.", self.name)),
                Line::Info(
                    "This program may take port 443 again when it restarts. To use both apps, \
                     change the port in the other app."
                        .into(),
                ),
            ],
        }
    }

    pub fn not_stopped(&self, error: &str) -> Line {
        Line::Bad(format!("Could not close {}: {error}", self.name))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// Stop with this exit code. `setup_note` is what reports should say about the failure.
    Refuse {
        exit: u8,
        setup_note: Option<&'static str>,
    },
    /// The user backed out. Nothing was changed.
    Cancelled,
    AskConflicts(Vec<Conflict>),
    /// Stop each, print how each went, then reply `ConflictsStopped`.
    StopConflicts(Vec<Conflict>),
    AskPort(PortOwner),
    /// Stop it, wait for the port, then reply `PortStopped`.
    StopPort(PortOwner),
    Go,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reply {
    Begin,
    /// Cancel, which the window offers beside the other two.
    Cancel,
    /// "Install anyway", or N.
    KeepConflicts,
    /// "Stop and install", or Y.
    StopConflicts,
    ConflictsStopped,
    /// Y or N to `AskPort`.
    Port(bool),
    /// Whether stopping the port's owner succeeded.
    PortStopped(bool),
}

/// The check in progress. It remembers what was asked, so a yes covers only that.
#[derive(Debug)]
pub struct Preflight {
    operation: Operation,
    windows: Version,
    flags: Flags,
    waiting: Waiting,
}

#[derive(Debug, Default)]
enum Waiting {
    #[default]
    Nothing,
    ConflictAnswer(Vec<Conflict>),
    ConflictStop,
    PortAnswer(PortOwner),
    PortStop,
}

struct Blocker {
    label: String,
    /// `None` for a shared, protected or unidentified process.
    owner: Option<PortOwner>,
}

impl Preflight {
    pub fn new(operation: Operation, windows: Version, flags: Flags) -> Self {
        Self {
            operation,
            windows,
            flags,
            waiting: Waiting::Nothing,
        }
    }

    /// The lines to print and what to do next. `started` gives a process's creation time.
    /// A reply that does not answer the last step starts over, which asks again.
    pub fn next(
        &mut self,
        reply: Reply,
        facts: &Facts,
        started: &dyn Fn(u32) -> Option<u64>,
    ) -> Fact<(Vec<Line>, Step)> {
        let mut lines = Vec::new();
        let step = match (std::mem::take(&mut self.waiting), reply) {
            (Waiting::ConflictAnswer(_), Reply::Cancel) => Step::Cancelled,
            (Waiting::ConflictAnswer(_), Reply::KeepConflicts) => {
                lines.push(kept_conflicts());
                self.port(&mut lines, facts, started)?
            }
            (Waiting::ConflictAnswer(asked), Reply::StopConflicts) => {
                let found = conflicts(facts, started);
                if found.is_empty() {
                    self.port(&mut lines, facts, started)?
                } else if found.iter().all(|conflict| asked.contains(conflict)) {
                    self.stop_conflicts(found)
                } else {
                    // Something new, or a reused id: the yes did not cover it.
                    detected(&mut lines, &found);
                    self.ask_conflicts(found)
                }
            }
            (Waiting::ConflictStop, Reply::ConflictsStopped) => {
                self.port(&mut lines, facts, started)?
            }
            (Waiting::PortAnswer(_), Reply::Port(false)) => {
                declined(&mut lines);
                self.refuse_port()
            }
            (Waiting::PortAnswer(asked), Reply::Port(true)) => match blocker(facts, started)? {
                None => Step::Go,
                Some(blocker) => match blocker.owner {
                    Some(owner) if owner.target == asked.target => self.stop_port(owner),
                    // Another owner now holds the port. Ask about that one instead.
                    _ => self.port(&mut lines, facts, started)?,
                },
            },
            (Waiting::PortStop, Reply::PortStopped(stopped)) => {
                if stopped && port_blocker(facts)?.is_none() {
                    lines.push(Line::Ok("Port 443 is now free.".into()));
                    Step::Go
                } else {
                    lines.push(Line::Bad("Could not free port 443.".into()));
                    self.refuse_port()
                }
            }
            _ => self.begin(&mut lines, facts, started)?,
        };
        Ok((lines, step))
    }

    fn begin(
        &mut self,
        lines: &mut Vec<Line>,
        facts: &Facts,
        started: &dyn Fn(u32) -> Option<u64>,
    ) -> Fact<Step> {
        if self.operation == Operation::Start {
            return self.port(lines, facts, started);
        }
        let windows = self.windows;
        if !windows.is_supported() {
            lines.push(Line::Bad(format!(
                "Unsupported Windows version ({windows}). You need Windows 10 version 1809 or \
                 later, or Windows 11."
            )));
            return Ok(Step::Refuse {
                exit: 3,
                setup_note: None,
            });
        }
        let found = conflicts(facts, started);
        if found.is_empty() {
            lines.push(Line::Ok("No conflicting apps found.".into()));
        } else {
            detected(lines, &found);
            if self.flags.stop_conflicts {
                return Ok(self.stop_conflicts(found));
            }
            if !self.flags.no_prompt {
                return Ok(self.ask_conflicts(found));
            }
            lines.push(kept_conflicts());
        }
        self.port(lines, facts, started)
    }

    fn port(
        &mut self,
        lines: &mut Vec<Line>,
        facts: &Facts,
        started: &dyn Fn(u32) -> Option<u64>,
    ) -> Fact<Step> {
        let Some(blocker) = blocker(facts, started)? else {
            return Ok(Step::Go);
        };
        lines.push(Line::Bad(format!(
            "Port 443 is in use by: {}",
            blocker.label
        )));
        let Some(owner) = blocker.owner else {
            lines.push(Line::Info(
                "This is a shared Windows process. Turn off the feature using this port (such as \
                 IIS or the SSTP VPN server) and try again."
                    .into(),
            ));
            needs_port(lines);
            return Ok(self.refuse_port());
        };
        if self.flags.free_port {
            return Ok(self.stop_port(owner));
        }
        if self.flags.no_prompt {
            declined(lines);
            return Ok(self.refuse_port());
        }
        self.waiting = Waiting::PortAnswer(owner.clone());
        Ok(Step::AskPort(owner))
    }

    fn ask_conflicts(&mut self, found: Vec<Conflict>) -> Step {
        self.waiting = Waiting::ConflictAnswer(found.clone());
        Step::AskConflicts(found)
    }

    fn stop_conflicts(&mut self, found: Vec<Conflict>) -> Step {
        self.waiting = Waiting::ConflictStop;
        Step::StopConflicts(found)
    }

    fn stop_port(&mut self, owner: PortOwner) -> Step {
        self.waiting = Waiting::PortStop;
        Step::StopPort(owner)
    }

    fn refuse_port(&self) -> Step {
        Step::Refuse {
            exit: 4,
            setup_note: (self.operation == Operation::Install).then_some("Port 443 is busy"),
        }
    }
}

fn detected(lines: &mut Vec<Line>, found: &[Conflict]) {
    let mut names: Vec<&str> = Vec::new();
    for conflict in found {
        if !names.contains(&conflict.name.as_str()) {
            names.push(&conflict.name);
        }
    }
    lines.push(Line::Bad(format!(
        "Conflicting software detected: {}",
        names.join(", ")
    )));
    lines.push(Line::Info(
        "These apps interfere with VasleshKon. Uninstall them to prevent future conflicts.".into(),
    ));
}

fn kept_conflicts() -> Line {
    Line::Info("No changes made. You may have trouble connecting.".into())
}

fn needs_port(lines: &mut Vec<Line>) {
    lines.push(Line::Info(
        "VasleshKon needs port 443. XAMPP/Apache, IIS, VMware and other local servers may use it."
            .into(),
    ));
}

fn declined(lines: &mut Vec<Line>) {
    lines.push(Line::Info("VasleshKon can stop it for you.".into()));
    needs_port(lines);
}

fn conflicts(facts: &Facts, started: &dyn Fn(u32) -> Option<u64>) -> Vec<Conflict> {
    conflicting(facts)
        .map(|found| Conflict {
            name: found.name().into(),
            target: match found {
                Conflicting::Program(process) => {
                    started(process.pid).map(|started| Target::Process {
                        pid: process.pid,
                        started,
                    })
                }
                Conflicting::Service(service) => Some(Target::Service {
                    name: service.name.clone(),
                }),
                Conflicting::Driver(name) => Some(Target::Driver { name: name.into() }),
            },
        })
        .collect()
}

/// What holds port 443, and whether exactly one thing can be stopped to free it.
fn blocker(facts: &Facts, started: &dyn Fn(u32) -> Option<u64>) -> Fact<Option<Blocker>> {
    let Some(pid) = port_blocker(facts)? else {
        return Ok(None);
    };
    let process = facts.processes.iter().flatten().find(|p| p.pid == pid);
    let name = process.map_or("unknown process", |p| &p.name);
    let services: Vec<_> = port_services(facts, pid).collect();
    let owner = match services[..] {
        [service] => Some((
            Some(service.display_name.clone()),
            Target::Service {
                name: service.name.clone(),
            },
        )),
        // Unread services could hide a shared process, and an unnamed one a protected one.
        [] if facts.windows_services.is_ok()
            && pid > 4
            && process.is_some()
            && !PROTECTED.iter().any(|p| p.eq_ignore_ascii_case(name)) =>
        {
            started(pid).map(|started| (None, Target::Process { pid, started }))
        }
        _ => None,
    };
    Ok(Some(Blocker {
        label: process_label(facts, pid),
        owner: owner.map(|(service, target)| PortOwner {
            name: name.into(),
            label: process_label(facts, pid),
            service,
            target,
        }),
    }))
}
