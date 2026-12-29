//! The system check: what Windows offers, what is installed and what went wrong last. It only
//! reads. The rules and the reports are here, and `vk-windows` asks Windows.

use std::fmt::Write;
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::thread;
use std::time::{Duration, Instant};

use crate::reports::{redact, replace_word};
use crate::status::{
    Facts, Phase, Routes, WindowsService, evaluate, is_active_adapter, is_local_service, is_owned,
    port_blocker, process_label,
};
use crate::wmi::WmiError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Pass,
    Warn,
    Fail,
    /// Does not apply right now.
    Skipped,
    /// This Windows does not have it.
    Unsupported,
    /// Could not be found out.
    Unknown,
}

impl Status {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Pass => "PASS",
            Self::Warn => "WARN",
            Self::Fail => "FAIL",
            Self::Skipped => "SKIPPED",
            Self::Unsupported => "UNSUPPORTED",
            Self::Unknown => "UNKNOWN",
        }
    }
}

/// The result of one check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Check {
    pub group: &'static str,
    pub name: &'static str,
    pub status: Status,
    /// Empty when the status says it all.
    pub note: String,
    /// What to do about it. Empty when there is nothing to do.
    pub advice: &'static str,
    pub error: Option<WmiError>,
}

impl Check {
    pub fn new(group: &'static str, name: &'static str, status: Status) -> Self {
        Self {
            group,
            name,
            status,
            note: String::new(),
            advice: "",
            error: None,
        }
    }

    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.note = note.into();
        self
    }

    pub fn advice(mut self, advice: &'static str) -> Self {
        self.advice = advice;
        self
    }

    /// The lines the window and the console print while the check runs.
    fn lines(&self) -> Vec<String> {
        let mark = match self.status {
            Status::Pass => "[+]",
            Status::Fail => "[!]",
            _ => "[i]",
        };
        let mut lines = vec![format!("{mark} {}: {}", self.name, self.status.name())];
        if !self.note.is_empty() {
            lines.push(format!("[i] {}", self.note));
        }
        lines
    }
}

/// A check that asks something that may hang, so it gets a thread and a time limit.
pub struct Probe {
    pub group: &'static str,
    pub name: &'static str,
    pub run: Box<dyn FnOnce() -> Check + Send>,
}

/// Prints `known`, then runs all `probes` at once and prints each as its turn comes. A probe that
/// breaks or takes longer than `limit` is unknown and stops no other. `None` once `print` returns
/// false, which cancels. A thread that hangs is left behind, because it cannot be ended safely.
pub fn run(
    known: Vec<Check>,
    probes: Vec<Probe>,
    limit: Duration,
    print: &mut dyn FnMut(&str) -> bool,
) -> Option<Vec<Check>> {
    let deadline = Instant::now() + limit;
    let waiting: Vec<_> = probes
        .into_iter()
        .map(|probe| {
            let (sender, answer) = channel();
            thread::spawn(move || {
                // Nobody waits any more after the time limit.
                let _ = sender.send((probe.run)());
            });
            (probe.group, probe.name, answer)
        })
        .collect();
    let answers = waiting.into_iter().map(|(group, name, answer)| {
        let left = deadline.saturating_duration_since(Instant::now());
        answer.recv_timeout(left).unwrap_or_else(|error| {
            Check::new(group, name, Status::Unknown).note(match error {
                RecvTimeoutError::Timeout => "Windows did not answer in time.",
                RecvTimeoutError::Disconnected => "The check stopped unexpectedly.",
            })
        })
    });
    let mut checks: Vec<Check> = Vec::new();
    for check in known.into_iter().chain(answers) {
        if checks.last().is_none_or(|last| last.group != check.group)
            && !print(&format!("# {}", check.group))
        {
            return None;
        }
        if !check.lines().iter().all(|line| print(line)) {
            return None;
        }
        checks.push(check);
    }
    Some(checks)
}

pub const WINDOWS: &str = "Windows";
pub const NETWORK: &str = "Network";
pub const INSTALLATION: &str = "Installation";
pub const WMI: &str = "WMI";

const REPAIR: &str = "Click Repair in VasleshKon.";

/// Everything that follows from what is observed anyway. `is_supported` is about the version of
/// Windows.
pub fn from_facts(facts: &Facts, is_supported: bool, elevated: Option<bool>) -> Vec<Check> {
    let status = evaluate(facts);
    let is_installed = !matches!(status.phase, Phase::NotInstalled | Phase::Unknown);
    let mut checks = vec![
        match is_supported {
            true => Check::new(WINDOWS, "Windows version", Status::Pass),
            false => Check::new(WINDOWS, "Windows version", Status::Unsupported)
                .advice("Update Windows. VasleshKon needs Windows 10 version 1809 or later."),
        },
        match elevated {
            Some(true) => Check::new(WINDOWS, "Administrator rights", Status::Pass),
            Some(false) => Check::new(WINDOWS, "Administrator rights", Status::Skipped)
                .note("Not needed for this check. Windows asks when a change needs them."),
            None => Check::new(WINDOWS, "Administrator rights", Status::Unknown),
        },
        windows_service(
            facts,
            "WMI service",
            "Winmgmt",
            Status::Fail,
            "Set the service \"Windows Management Instrumentation\" to Automatic and start it.",
        ),
        windows_service(
            facts,
            "DNS Client service",
            "Dnscache",
            Status::Warn,
            "The DNS Client service is off, so DNS rules have no effect. VasleshKon uses hosts \
             entries instead.",
        ),
    ];
    checks.push(port(facts));
    checks.push(match &facts.adapters {
        Err(_) => Check::new(NETWORK, "Network adapters", Status::Unknown),
        Ok(adapters) => {
            let active = adapters
                .iter()
                .filter(|a| is_active_adapter(a.up, a.hardware, &a.name, &a.description))
                .count();
            let status = if active > 0 {
                Status::Pass
            } else {
                Status::Warn
            };
            Check::new(NETWORK, "Network adapters", status)
                .note(format!("{active} active of {}.", adapters.len()))
        }
    });
    let Routes {
        hosts, dns_rule, ..
    } = status.routes;
    checks.push(route(
        "Hosts entries",
        facts.hosts.is_ok(),
        hosts,
        is_installed,
        "The DNS rule does the work alone.",
    ));
    checks.push(route(
        "DNS rule",
        facts.dns_rules.is_ok(),
        dns_rule,
        is_installed,
        "The hosts entries do the work alone.",
    ));

    let state = Check::new(INSTALLATION, "Installation", Status::Pass);
    checks.push(match status.phase {
        _ if status.setup_unfinished => Check::new(INSTALLATION, "Installation", Status::Fail)
            .note("The last setup did not finish.")
            .advice(REPAIR),
        Phase::RepairNeeded => Check::new(INSTALLATION, "Installation", Status::Fail)
            .note("Incomplete.")
            .advice(REPAIR),
        Phase::Unknown => Check::new(INSTALLATION, "Installation", Status::Unknown).note(format!(
            "Could not read: {}.",
            status.unknown_facts.join(", ")
        )),
        Phase::NotInstalled => state.note("Not installed."),
        Phase::Stopped => state.note("Installed and stopped."),
        Phase::Running => state.note("Installed and running."),
    });
    let own = Check::new(INSTALLATION, "VasleshKon service", Status::Pass);
    checks.push(match &facts.service {
        Err(_) => Check::new(INSTALLATION, "VasleshKon service", Status::Unknown),
        Ok(None) if is_installed => Check::new(INSTALLATION, "VasleshKon service", Status::Fail)
            .note("Missing.")
            .advice(REPAIR),
        Ok(None) => {
            Check::new(INSTALLATION, "VasleshKon service", Status::Skipped).note("Not installed.")
        }
        Ok(Some(service)) if !is_owned(facts, service) || !is_local_service(service) => {
            Check::new(INSTALLATION, "VasleshKon service", Status::Fail)
                .note("The service runs another program or uses another account.")
        }
        Ok(Some(service)) if service.running => own.note("Running."),
        Ok(Some(_)) => own.note("Stopped."),
    });
    checks.push(match facts.exe_present {
        Err(_) => Check::new(INSTALLATION, "Program files", Status::Unknown),
        Ok(true) => Check::new(INSTALLATION, "Program files", Status::Pass),
        Ok(false) if is_installed => Check::new(INSTALLATION, "Program files", Status::Fail)
            .note("The service program is missing.")
            .advice(REPAIR),
        Ok(false) => {
            Check::new(INSTALLATION, "Program files", Status::Skipped).note("Not installed.")
        }
    });
    checks
}

/// `off` is what it means when the service is disabled or missing.
fn windows_service(
    facts: &Facts,
    name: &'static str,
    service: &str,
    off: Status,
    advice: &'static str,
) -> Check {
    let find = |services: &[WindowsService]| {
        let found = services
            .iter()
            .find(|s| s.name.eq_ignore_ascii_case(service));
        found.map(|s| (s.running, s.disabled))
    };
    let check = |status| Check::new(WINDOWS, name, status);
    match facts.windows_services.as_deref().map(find) {
        Err(_) => check(Status::Unknown),
        Ok(None) => check(off).note("Missing.").advice(advice),
        Ok(Some((_, true))) => check(off).note("Disabled.").advice(advice),
        Ok(Some((true, false))) => check(Status::Pass),
        // Windows starts it when something asks.
        Ok(Some((false, false))) => check(Status::Warn).note("Not running."),
    }
}

fn port(facts: &Facts) -> Check {
    let check = |status| Check::new(NETWORK, "Port 443", status);
    match port_blocker(facts) {
        Err(_) => check(Status::Unknown),
        Ok(None) => check(Status::Pass),
        Ok(Some(pid)) => check(Status::Fail)
            .note(format!("In use by {}.", process_label(facts, pid)))
            .advice("Close the program that uses port 443, or change its port, and try again."),
    }
}

fn route(
    name: &'static str,
    is_readable: bool,
    is_there: bool,
    is_installed: bool,
    alone: &'static str,
) -> Check {
    let check = |status| Check::new(NETWORK, name, status);
    match (is_readable, is_there, is_installed) {
        (false, ..) => check(Status::Unknown),
        (_, true, true) => check(Status::Pass),
        (_, true, false) => check(Status::Warn).note("Left over from an earlier installation."),
        (_, false, true) => check(Status::Warn).note(alone),
        (_, false, false) => check(Status::Skipped).note("Not installed."),
    }
}

/// The last change that did not work.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LastFailure {
    pub operation: String,
    pub code: String,
    pub detail: String,
}

/// Everything a report shows. Goes through `masked` before anyone sees it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub about: Vec<(&'static str, String)>,
    /// Empty when no check has run.
    pub checks: Vec<Check>,
    pub failure: Option<LastFailure>,
}

impl Report {
    /// Takes out `names`, such as those of the user and the computer, and whatever `redact` knows.
    /// Every way out of the program uses this, so nothing is masked in one report and not in
    /// another.
    pub fn masked(mut self, names: &[String]) -> Self {
        let mask = |text: &mut String| {
            for name in names.iter().filter(|name| !name.is_empty()) {
                *text = replace_word(text, name, "<name>");
            }
            *text = redact(text);
        };
        self.about.iter_mut().for_each(|(_, value)| mask(value));
        self.checks.iter_mut().for_each(|c| mask(&mut c.note));
        if let Some(failure) = &mut self.failure {
            mask(&mut failure.detail);
        }
        self
    }

    /// Each piece of advice once.
    pub fn advice(&self) -> Vec<&'static str> {
        let mut all = Vec::new();
        for check in self.checks.iter().filter(|check| !check.advice.is_empty()) {
            if !all.contains(&check.advice) {
                all.push(check.advice);
            }
        }
        all
    }

    pub fn text(&self) -> String {
        let rule = "-".repeat(50);
        let mut text = format!("{rule}\nVasleshKon diagnostic report\n{rule}\n");
        // Writing to a string cannot fail.
        for (name, value) in &self.about {
            let _ = writeln!(text, "{name}: {value}");
        }
        let _ = writeln!(text, "\n# Checks");
        if self.checks.is_empty() {
            let _ = writeln!(text, "No system check has run.");
        }
        for check in &self.checks {
            let note = if check.note.is_empty() { "" } else { " - " };
            let status = check.status.name();
            let _ = writeln!(text, "[{status}] {}{note}{}", check.name, check.note);
        }
        for check in &self.checks {
            if let Some(error) = &check.error {
                let _ = writeln!(text, "\n# Details: {}", check.name);
                for (name, value) in error.fields() {
                    let _ = writeln!(text, "{name}: {value}");
                }
            }
        }
        let _ = writeln!(text, "\n# Last failed change");
        match &self.failure {
            None => {
                let _ = writeln!(text, "None since VasleshKon was opened.");
            }
            Some(failure) => {
                let _ = writeln!(text, "{}: {}", failure.operation, failure.code);
                let _ = writeln!(text, "{}", failure.detail);
            }
        }
        if !self.advice().is_empty() {
            let _ = writeln!(text, "\n# What to do\n{}", self.advice().join("\n"));
        }
        text.replace('\n', "\r\n")
    }
}
