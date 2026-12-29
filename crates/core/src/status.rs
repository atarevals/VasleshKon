use std::net::{Ipv4Addr, SocketAddr};

use crate::install::Run;
use crate::services::Service;

pub const PROXY_PORT: u16 = 443;
/// The other ports of Discord's voice servers: all that Cloudflare offers for TLS.
pub const VOICE_PORTS: [u16; 5] = [2053, 2083, 2087, 2096, 8443];
pub const UPDATE_BRIDGE_PORT: u16 = 44380;

const HOSTS_BEGIN: &str = "# >>> VasleshKon BEGIN (generated automatically - do not edit)";
const CONFLICTS: [&str; 14] = [
    "goodbyedpi",
    "zapret",
    "winws",
    "spoofdpi",
    "byedpi",
    "ciadpi",
    "greentunnel",
    "powertunnel",
    "dpiscord",
    "nodpi",
    "splitwire",
    "dpitunnel",
    "dpi-tunnel",
    "windivert",
];
const PHYSICAL_ADAPTERS: [&str; 6] = [
    "Wi-Fi", "Wireless", "Ethernet", "Realtek", "Intel", "Killer",
];
const VIRTUAL_ADAPTERS: [&str; 10] = [
    "Loopback",
    "vEthernet",
    "WSL",
    "Hyper-V",
    "TAP",
    "TUN",
    "VPN",
    "WARP",
    "ZeroTier",
    "Tailscale",
];

/// The fact exists on the machine but could not be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unreadable;

impl From<&Unreadable> for Unreadable {
    fn from(error: &Unreadable) -> Self {
        *error
    }
}

pub type Fact<T> = Result<T, Unreadable>;

/// Raw observations. Every rule about them lives in this module.
/// Text facts are decoded and carry no byte order mark.
#[derive(Clone, Debug)]
pub struct Facts {
    /// Path where setup installs the service executable.
    pub expected_exe: String,
    /// Our service by its registered name, whoever owns it.
    pub service: Fact<Option<ProxyService>>,
    pub exe_present: Fact<bool>,
    /// Text of `service.conf`. `None` when the file is missing.
    pub config: Fact<Option<String>>,
    /// Hosts file text, empty when the file is missing.
    pub hosts: Fact<String>,
    pub dns_rules: Fact<Vec<DnsRule>>,
    pub adapters: Fact<Vec<Adapter>>,
    /// Listening TCP sockets, IPv4 before IPv6.
    pub listeners: Fact<Vec<Listener>>,
    pub processes: Fact<Vec<Process>>,
    pub windows_services: Fact<Vec<WindowsService>>,
    pub running_drivers: Fact<Vec<String>>,
    /// Arguments of the scheduled task from older versions. `None` without a task.
    pub legacy_task: Fact<Option<String>>,
    /// Text of the learned method file. `None` when the file is missing.
    pub learned_method: Fact<Option<String>>,
    /// Journal of the last setup run. `None` without one.
    pub setup_journal: Fact<Option<String>>,
}

#[derive(Clone, Debug)]
pub struct ProxyService {
    /// Registered command line, quotes included.
    pub path: String,
    pub account: String,
    pub auto_start: bool,
    pub demand_start: bool,
    pub running: bool,
    /// Zero when stopped.
    pub pid: u32,
}

#[derive(Clone, Debug)]
pub struct DnsRule {
    pub comment: String,
    pub display_name: String,
}

#[derive(Clone, Debug)]
pub struct Adapter {
    pub name: String,
    pub description: String,
    pub up: bool,
    pub hardware: bool,
    pub ipv4_dns: Vec<Ipv4Addr>,
}

#[derive(Clone, Debug)]
pub struct Listener {
    pub address: SocketAddr,
    pub pid: u32,
}

#[derive(Clone, Debug)]
pub struct Process {
    /// Image name without `.exe`.
    pub name: String,
    pub pid: u32,
    /// Only used for `powershell`. Leave it empty for every other process.
    pub command_line: Fact<String>,
}

#[derive(Clone, Debug)]
pub struct WindowsService {
    pub name: String,
    pub display_name: String,
    pub pid: u32,
    pub running: bool,
    pub disabled: bool,
}

/// Lifecycle as far as observation can tell. Starting and stopping belong to operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Unknown,
    NotInstalled,
    RepairNeeded,
    Stopped,
    Running,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Startup {
    Unknown,
    Absent,
    Automatic,
    Manual,
    NeedsRepair,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BridgeState {
    NotApplicable,
    On,
    OffInSettings,
    Stopped,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetupAction {
    Install,
    Repair,
}

/// An unreadable route is `false` here and named in `Status::unknown_facts`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Routes {
    pub hosts: bool,
    pub dns_rule: bool,
    pub system_dns_cloudflare: bool,
}

/// Values are the saved text, which may name a method this version does not know.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppliedSettings {
    pub mode: String,
    pub learned_method: String,
    pub dns: String,
    pub bridge: bool,
    pub tray: bool,
    pub manual_connect: bool,
    pub problems_only_log: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    Conflicts(Vec<String>),
    PortOwner(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AvailableActions {
    /// `None` while the phase is unknown.
    pub setup: Option<SetupAction>,
    pub can_start: bool,
    pub can_stop: bool,
    pub can_remove: bool,
    pub can_fix_discord: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub phase: Phase,
    /// Known services in canonical order.
    pub services: Vec<Service>,
    pub routes: Routes,
    pub startup: Startup,
    /// `None` when an unreadable fact decides it.
    pub bridge: Option<BridgeState>,
    /// `None` when the config file is unreadable.
    pub applied: Option<AppliedSettings>,
    pub problem: Option<Problem>,
    pub actions: AvailableActions,
    pub unknown_facts: Vec<&'static str>,
    /// The last setup was interrupted or could not be finished. Repairing starts with that.
    pub setup_unfinished: bool,
}

/// A `statusjson` value. The CLI turns it into JSON.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JsonValue {
    Bool(bool),
    Text(String),
    List(Vec<String>),
}

pub fn evaluate(facts: &Facts) -> Status {
    let healthy = service_healthy(facts);
    let exists = service_or_task_exists(facts);
    let hosts = hosts_active(facts);
    let dns_rule = dns_rule_active(facts);
    let proxy = proxy_ready(facts);
    let routed = or([hosts, dns_rule]);
    let installed = and(healthy, routed);

    let unfinished = setup_unfinished(facts);
    let phase = match (installed, proxy, or([routed, exists])) {
        _ if unfinished == Ok(true) => Phase::RepairNeeded,
        (Ok(false), _, Ok(true)) => Phase::RepairNeeded,
        _ if unfinished.is_err() => Phase::Unknown,
        (Ok(true), Ok(true), _) => Phase::Running,
        (Ok(true), Ok(false), _) => Phase::Stopped,
        (Ok(false), _, Ok(false)) => Phase::NotInstalled,
        _ => Phase::Unknown,
    };
    let startup = match (healthy, exists) {
        (Ok(true), _)
            if facts
                .service
                .as_ref()
                .is_ok_and(|s| s.as_ref().is_some_and(|s| s.demand_start)) =>
        {
            Startup::Manual
        }
        (Ok(true), _) => Startup::Automatic,
        (Ok(false), Ok(true)) => Startup::NeedsRepair,
        (Ok(false), Ok(false)) => Startup::Absent,
        _ => Startup::Unknown,
    };

    let names = installed_services(facts);
    let has = |service: Service| {
        names
            .as_ref()
            .map(|names| names.iter().any(|n| n.eq_ignore_ascii_case(service.name())))
            .map_err(Unreadable::from)
    };
    let discord_installed = and(installed, has(Service::Discord));
    let bridge_enabled = option(facts, "bridge", "on").map(|v| !v.eq_ignore_ascii_case("off"));
    let bridge = match (bridge_ready(facts), discord_installed, bridge_enabled) {
        (Ok(true), _, _) => Some(BridgeState::On),
        (Ok(false), Ok(false), _) => Some(BridgeState::NotApplicable),
        (Ok(false), Ok(true), Ok(false)) => Some(BridgeState::OffInSettings),
        (Ok(false), Ok(true), Ok(true)) => Some(BridgeState::Stopped),
        _ => None,
    };

    let conflicts = conflicts(facts);
    let problem = if conflicts.is_empty() {
        port_owner(facts).ok().flatten().map(Problem::PortOwner)
    } else {
        Some(Problem::Conflicts(conflicts))
    };

    Status {
        phase,
        services: Service::ALL
            .into_iter()
            .filter(|&s| has(s) == Ok(true))
            .collect(),
        routes: Routes {
            hosts: hosts == Ok(true),
            dns_rule: dns_rule == Ok(true),
            system_dns_cloudflare: system_dns_is_cloudflare(facts) == Ok(true),
        },
        startup,
        bridge,
        applied: applied_settings(facts).ok(),
        problem,
        actions: AvailableActions {
            setup: match phase {
                Phase::Unknown => None,
                Phase::NotInstalled => Some(SetupAction::Install),
                _ => Some(SetupAction::Repair),
            },
            can_start: phase == Phase::Stopped,
            can_stop: proxy == Ok(true),
            can_remove: or([healthy, routed, proxy]) == Ok(true),
            can_fix_discord: phase == Phase::Running && has(Service::Discord) == Ok(true),
        },
        unknown_facts: unknown_facts(facts),
        setup_unfinished: unfinished == Ok(true),
    }
}

/// The 17 `statusjson` fields in their original order. Fails when the headline is unknown
/// or a file is unreadable, because these fields cannot say "unknown".
pub fn status_json(facts: &Facts) -> Fact<[(&'static str, JsonValue); 17]> {
    use JsonValue::{Bool, List, Text};

    if evaluate(facts).phase == Phase::Unknown {
        return Err(Unreadable);
    }
    let healthy = service_healthy(facts) == Ok(true);
    let service_exists = matches!(facts.service, Ok(Some(_)));
    let task_problem = if service_exists && !healthy {
        "service"
    } else if matches!(facts.legacy_task, Ok(Some(_))) {
        "legacy"
    } else {
        ""
    };
    Ok([
        ("services", List(installed_services(facts)?)),
        ("hosts", Bool(hosts_active(facts)?)),
        ("dns", Bool(dns_rule_active(facts) == Ok(true))),
        ("sysdns", Bool(system_dns_is_cloudflare(facts) == Ok(true))),
        ("proxy", Bool(proxy_ready(facts) == Ok(true))),
        (
            "portbusy",
            Text(port_owner(facts).ok().flatten().unwrap_or_default()),
        ),
        ("task", Bool(healthy)),
        (
            "taskexists",
            Bool(service_or_task_exists(facts) == Ok(true)),
        ),
        ("taskproblem", Text(task_problem.into())),
        ("mode", Text(mode(facts).unwrap_or_default())),
        ("learned", Text(learned_method(facts)?)),
        ("dnspref", Text(option(facts, "dns", "auto")?)),
        ("bridge", Bool(bridge_ready(facts) == Ok(true))),
        ("bridgeset", Text(option(facts, "bridge", "on")?)),
        ("tray", Text(option(facts, "tray", "on")?)),
        ("loglevel", Text(option(facts, "log", "normal")?)),
        ("conflicts", List(conflicts(facts))),
    ])
}

/// Whether the last setup run was interrupted, or could not be finished or read.
fn setup_unfinished(facts: &Facts) -> Fact<bool> {
    let journal = facts.setup_journal.as_ref()?.as_deref();
    Ok(journal.is_some_and(|text| !matches!(Run::resume(text), Ok(None))))
}

/// True if any fact is true, even when another is unreadable.
fn or(facts: impl IntoIterator<Item = Fact<bool>>) -> Fact<bool> {
    let mut result = Ok(false);
    for fact in facts {
        match fact {
            Ok(true) => return Ok(true),
            Ok(false) => {}
            Err(Unreadable) => result = Err(Unreadable),
        }
    }
    result
}

/// False if either fact is false, even when the other is unreadable.
fn and(a: Fact<bool>, b: Fact<bool>) -> Fact<bool> {
    or([a.map(|v| !v), b.map(|v| !v)]).map(|v| !v)
}

fn contains_any(text: &str, needles: &[&str]) -> bool {
    let text = text.to_ascii_lowercase();
    needles
        .iter()
        .any(|n| text.contains(&n.to_ascii_lowercase()))
}

fn strip_prefix_ignore_case<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let head = text.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| &text[prefix.len()..])
}

pub fn is_owned(facts: &Facts, service: &ProxyService) -> bool {
    service.path.trim_matches('"').to_lowercase() == facts.expected_exe.to_lowercase()
}

pub(crate) fn is_local_service(service: &ProxyService) -> bool {
    let account: String = service.account.split_whitespace().collect();
    account.eq_ignore_ascii_case(r"NTAUTHORITY\LocalService")
}

fn service_healthy(facts: &Facts) -> Fact<bool> {
    let service = facts.service.as_ref().map_err(Unreadable::from);
    let registered = service.map(|s| {
        s.as_ref().is_some_and(|s| {
            is_owned(facts, s)
                && is_local_service(s)
                && if manual_connect(facts) {
                    s.demand_start
                } else {
                    s.auto_start
                }
        })
    });
    let config_present = facts.config.as_ref().map(Option::is_some);
    let files = and(facts.exe_present, config_present.map_err(Unreadable::from));
    and(registered, files)
}

fn service_or_task_exists(facts: &Facts) -> Fact<bool> {
    let service = facts.service.as_ref().map(Option::is_some);
    let task = facts.legacy_task.as_ref().map(Option::is_some);
    or([service, task].map(|f| f.map_err(Unreadable::from)))
}

fn hosts_active(facts: &Facts) -> Fact<bool> {
    let hosts = facts.hosts.as_ref()?.to_ascii_lowercase();
    Ok(hosts.contains(&HOSTS_BEGIN.to_ascii_lowercase()))
}

fn own_dns_rules(facts: &Facts) -> Fact<impl Iterator<Item = &DnsRule>> {
    let rules = facts.dns_rules.as_ref()?;
    Ok(rules
        .iter()
        .filter(|r| r.comment.eq_ignore_ascii_case("VasleshKon")))
}

fn dns_rule_active(facts: &Facts) -> Fact<bool> {
    Ok(own_dns_rules(facts)?.next().is_some())
}

/// Whether system DNS actions cover an adapter: connected, physical and not a tunnel.
pub fn is_active_adapter(up: bool, hardware: bool, name: &str, description: &str) -> bool {
    up && (hardware || contains_any(description, &PHYSICAL_ADAPTERS))
        && !contains_any(name, &VIRTUAL_ADAPTERS)
}

fn system_dns_is_cloudflare(facts: &Facts) -> Fact<bool> {
    Ok(facts.adapters.as_ref()?.iter().any(|a| {
        is_active_adapter(a.up, a.hardware, &a.name, &a.description)
            && a.ipv4_dns.contains(&Ipv4Addr::new(1, 1, 1, 1))
    }))
}

/// Older versions run the proxy as a PowerShell script.
fn is_legacy_proxy(facts: &Facts, pid: u32) -> Fact<bool> {
    let process = facts.processes.as_ref()?.iter().find(|p| p.pid == pid);
    match process {
        Some(p) if p.name.eq_ignore_ascii_case("powershell") => {
            let command_line = p.command_line.as_ref()?.to_ascii_lowercase();
            Ok(command_line.contains("vasleshkon-proxy.ps1"))
        }
        _ => Ok(false),
    }
}

fn is_own_process(facts: &Facts, pid: u32) -> Fact<bool> {
    let service = facts.service.as_ref().map_err(Unreadable::from);
    let is_service = service.map(|s| s.as_ref().is_some_and(|s| s.pid > 0 && s.pid == pid));
    or([is_service, is_legacy_proxy(facts, pid)])
}

fn listens(facts: &Facts, port: u16, is_ours: impl Fn(u32) -> Fact<bool>) -> Fact<bool> {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let listeners = facts.listeners.as_ref()?.iter();
    or(listeners
        .filter(|l| l.address == address)
        .map(|l| is_ours(l.pid)))
}

fn proxy_ready(facts: &Facts) -> Fact<bool> {
    match &facts.service {
        Ok(Some(s)) if !is_owned(facts, s) || !s.running || s.pid == 0 => Ok(false),
        Ok(Some(s)) => listens(facts, PROXY_PORT, |pid| Ok(pid == s.pid)),
        Ok(None) => listens(facts, PROXY_PORT, |pid| is_legacy_proxy(facts, pid)),
        Err(Unreadable) => listens(facts, PROXY_PORT, |_| Err(Unreadable)),
    }
}

fn bridge_ready(facts: &Facts) -> Fact<bool> {
    listens(facts, UPDATE_BRIDGE_PORT, |pid| is_own_process(facts, pid))
}

fn port_owner(facts: &Facts) -> Fact<Option<String>> {
    if proxy_ready(facts)? {
        return Ok(None);
    }
    Ok(port_blocker(facts)?.map(|pid| process_label(facts, pid)))
}

/// Names what verifiably keeps the proxy from port 443. `None` also when that is unknown.
pub fn port_conflict(facts: &Facts) -> Option<String> {
    let pid = port_blocker(facts).ok()??;
    Some(process_label(facts, pid))
}

/// The first process other than ours that keeps the proxy from listening on port 443.
pub(crate) fn port_blocker(facts: &Facts) -> Fact<Option<u32>> {
    for listener in facts.listeners.as_ref()? {
        let ip = listener.address.ip();
        let blocks = listener.address.port() == PROXY_PORT
            && (ip == Ipv4Addr::LOCALHOST || ip.is_unspecified());
        if blocks && !is_own_process(facts, listener.pid)? {
            return Ok(Some(listener.pid));
        }
    }
    Ok(None)
}

/// The Windows services behind a process that holds port 443.
pub(crate) fn port_services(facts: &Facts, pid: u32) -> impl Iterator<Item = &WindowsService> {
    facts
        .windows_services
        .iter()
        .flatten()
        .filter(move |s| match pid {
            // The kernel holds the port for IIS or SSTP.
            4 => {
                s.running
                    && ["W3SVC", "SstpSvc"]
                        .iter()
                        .any(|n| s.name.eq_ignore_ascii_case(n))
            }
            _ => s.pid == pid,
        })
}

pub(crate) fn process_label(facts: &Facts, pid: u32) -> String {
    let mut processes = facts.processes.iter().flatten();
    let name = processes
        .find(|p| p.pid == pid)
        .map_or("unknown process", |p| &p.name);
    let services: Vec<&str> = port_services(facts, pid)
        .map(|s| s.display_name.as_str())
        .collect();
    if services.is_empty() {
        format!("{name} (PID {pid})")
    } else {
        format!("{name} (PID {pid}) · service: {}", services.join(", "))
    }
}

/// Something on the machine that fights with the proxy.
pub(crate) enum Conflicting<'a> {
    Program(&'a Process),
    Service(&'a WindowsService),
    Driver(&'a str),
}

impl<'a> Conflicting<'a> {
    pub(crate) fn name(&self) -> &'a str {
        match *self {
            Self::Program(process) => &process.name,
            Self::Service(service) => &service.name,
            Self::Driver(name) => name,
        }
    }
}

/// Programs, then services, then drivers.
pub(crate) fn conflicting(facts: &Facts) -> impl Iterator<Item = Conflicting<'_>> {
    let processes = facts.processes.iter().flatten();
    let services = facts.windows_services.iter().flatten();
    let drivers = facts.running_drivers.iter().flatten();
    processes
        .filter(|p| contains_any(&p.name, &CONFLICTS))
        .map(Conflicting::Program)
        .chain(
            services
                .filter(|s| {
                    contains_any(&s.name, &CONFLICTS) || contains_any(&s.display_name, &CONFLICTS)
                })
                .filter(|s| s.running || !s.disabled)
                .map(Conflicting::Service),
        )
        .chain(
            drivers
                .filter(|d| contains_any(d, &["windivert"]))
                .map(|d| Conflicting::Driver(d)),
        )
}

/// Reports what is known. Unreadable sources are named in `unknown_facts`.
fn conflicts(facts: &Facts) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for name in conflicting(facts).map(|found| found.name()) {
        if !names.iter().any(|known| known == name) {
            names.push(name.into());
        }
    }
    names
}

fn config_value<'a>(config: &'a str, key: &str) -> Option<&'a str> {
    config
        .lines()
        .find_map(|line| strip_prefix_ignore_case(line, key)?.strip_prefix('='))
}

fn option(facts: &Facts, key: &str, default: &str) -> Fact<String> {
    let config = facts.config.as_ref()?.as_deref().unwrap_or_default();
    Ok(config_value(config, key).unwrap_or(default).into())
}

fn mode(facts: &Facts) -> Fact<String> {
    let mode = match facts.config.as_ref()? {
        Some(config) => config_value(config, "mode").unwrap_or_default(),
        None => {
            let arguments = facts.legacy_task.as_ref()?.as_deref().unwrap_or_default();
            first_run_after(arguments, "-Mode ", |c| c.is_alphanumeric() || c == '_')
                .unwrap_or_default()
        }
    };
    Ok(mode.into())
}

fn learned_method(facts: &Facts) -> Fact<String> {
    let text = facts.learned_method.as_ref()?.as_deref();
    let text = text.unwrap_or_default().trim();
    let version = strip_prefix_ignore_case(text, "v").and_then(|rest| rest.split_once(':'));
    Ok(match version {
        Some((digits, method))
            if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) =>
        {
            method.into()
        }
        _ => text.into(),
    })
}

fn manual_connect(facts: &Facts) -> bool {
    option(facts, "autoconnect", "on").is_ok_and(|v| v.eq_ignore_ascii_case("off"))
}

fn applied_settings(facts: &Facts) -> Fact<AppliedSettings> {
    Ok(AppliedSettings {
        dns: option(facts, "dns", "auto")?,
        bridge: !option(facts, "bridge", "on")?.eq_ignore_ascii_case("off"),
        manual_connect: manual_connect(facts),
        tray: !option(facts, "tray", "on")?.eq_ignore_ascii_case("off"),
        problems_only_log: option(facts, "log", "normal")?.eq_ignore_ascii_case("problems"),
        mode: mode(facts).unwrap_or_default(),
        learned_method: learned_method(facts).unwrap_or_default(),
    })
}

/// Saved names in saved order. Names outside the config file are not validated.
fn installed_services(facts: &Facts) -> Fact<Vec<String>> {
    let config = facts.config.as_ref()?.as_deref().unwrap_or_default();
    if let Some(saved) = config_value(config, "services") {
        return Ok(Service::ALL
            .iter()
            .map(|s| s.name())
            .filter(|name| saved.split(',').any(|s| s.eq_ignore_ascii_case(name)))
            .map(String::from)
            .collect());
    }
    let hosts = facts.hosts.as_ref()?;
    let is_name = |c: char| c.is_ascii_alphabetic() || c == ',' || c == ' ';
    if let Some(saved) = first_run_after(hosts, "# Services: ", is_name) {
        // Spaces around a comma are separators. Spaces at either end belong to the name.
        let mut names: Vec<&str> = saved.split(',').collect();
        let last = names.len() - 1;
        for (i, name) in names.iter_mut().enumerate() {
            if i > 0 {
                *name = name.trim_start();
            }
            if i < last {
                *name = name.trim_end();
            }
        }
        return Ok(names
            .into_iter()
            .filter(|n| !n.is_empty())
            .map(String::from)
            .collect());
    }
    if hosts_active(facts)? {
        // Version 1.0.0 wrote no service list.
        return Ok(vec![Service::Discord.name().into()]);
    }
    let rule = own_dns_rules(facts)?.next();
    let saved = rule.and_then(|r| strip_prefix_ignore_case(&r.display_name, "VasleshKon:"));
    Ok(match saved {
        Some(saved) if !saved.is_empty() => saved.split(',').map(String::from).collect(),
        _ => Vec::new(),
    })
}

/// First non-empty run of accepted characters that directly follows `marker`.
fn first_run_after<'a>(
    text: &'a str,
    marker: &str,
    accept: impl Fn(char) -> bool,
) -> Option<&'a str> {
    text.match_indices(marker).find_map(|(at, _)| {
        let rest = &text[at + marker.len()..];
        let end = rest.find(|c| !accept(c)).unwrap_or(rest.len());
        (end > 0).then(|| &rest[..end])
    })
}

fn unknown_facts(facts: &Facts) -> Vec<&'static str> {
    let mut listeners = facts.listeners.iter().flatten();
    [
        ("service", facts.service.is_err()),
        ("service_exe", facts.exe_present.is_err()),
        ("config", facts.config.is_err()),
        ("hosts", facts.hosts.is_err()),
        ("dns_rules", facts.dns_rules.is_err()),
        ("adapters", facts.adapters.is_err()),
        ("listeners", facts.listeners.is_err()),
        // An unreadable command line matters only for a process that holds one of our ports.
        (
            "processes",
            facts.processes.is_err()
                || listeners.any(|l| {
                    [PROXY_PORT, UPDATE_BRIDGE_PORT].contains(&l.address.port())
                        && is_legacy_proxy(facts, l.pid).is_err()
                }),
        ),
        ("windows_services", facts.windows_services.is_err()),
        ("running_drivers", facts.running_drivers.is_err()),
        ("legacy_task", facts.legacy_task.is_err()),
        ("learned_method", facts.learned_method.is_err()),
        ("setup_journal", facts.setup_journal.is_err()),
    ]
    .into_iter()
    .filter_map(|(name, unread)| unread.then_some(name))
    .collect()
}
