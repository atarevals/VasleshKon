//! The connection test (B-016) as a state machine. The caller does the DNS queries, probes and
//! requests and shows the lines; this decides what happens next. Dropping it cancels the test.
//!
//! Start with `Event::Start`. Answer `Print`, `PreferResolver` and `Save` with `Event::Next`,
//! and every other action with its result, until `Done`.

use std::collections::VecDeque;
use std::net::Ipv4Addr;

use crate::config::{Dns, Mode};
use crate::methods::{Method, MethodState, pick_best, strategies};
use crate::resolver::{RESOLVERS, build_query};
use crate::services::Service;
use crate::session::{Probe, test_host};
use crate::status::{
    BridgeState, Facts, Startup, conflicting, evaluate, port_blocker, process_label,
};

/// Only count explicit ping replies. Voice transport statistics can use a
/// timeout sentinel when the client has no round-trip measurement yet.
pub fn voice_report(log: &str) -> Option<String> {
    let (mut sent, mut timeouts) = (0, 0);
    let mut replies = Vec::new();
    for line in log.lines() {
        if line.contains("Sending ping to ") {
            sent += 1;
        } else if line.contains("Ping timeout from: ") {
            timeouts += 1;
        } else if line.contains("Ping received from ")
            && let Some((_, value)) = line.rsplit_once(", rtt: ")
            && let Ok(ms) = value.trim().parse::<u32>()
        {
            replies.push(ms);
        }
    }
    if replies.is_empty() && sent == 0 && timeouts == 0 {
        return None;
    }
    replies.sort_unstable();
    let n = replies.len();
    let timing = if n == 0 {
        "no RTT samples".to_string()
    } else {
        let median = u32::midpoint(replies[(n - 1) / 2], replies[n / 2]);
        format!(
            "min/median/max {}/{median}/{} ms",
            replies[0],
            replies[n - 1]
        )
    };
    Some(format!(
        "[i] Discord voice log (recent history, all endpoints): {sent} probes, {n} replies, {timeouts} timeouts, {timing}"
    ))
}

const REGION_ADVICE: &str = "[!] Discord chose a voice or live server that does not answer on this connection. In Discord, change Edit Channel > Region Override and try again.";

/// How often each Discord media server answered the first UDP packet. "No route" in Discord means
/// that it did not. The log names the server only when an attempt starts, and an attempt fails by
/// timing out, so a failure belongs to the oldest open attempt and a success to the newest.
/// Ends with advice when a server never answered: Discord picks the server, and only a different
/// region makes it pick again.
pub fn media_report(log: &str) -> Vec<String> {
    let mut open: Vec<&str> = Vec::new();
    let mut servers: Vec<(&str, u32, u32)> = Vec::new();
    for line in log.lines().filter(|line| line.contains("(udp_socket.cpp")) {
        if let Some((_, rest)) = line.split_once("TryConnect: ") {
            open.push(rest.split(' ').next().unwrap_or_default());
        } else if let Some((_, result)) = line.split_once("ConnectionAttemptFinished: ")
            && !open.is_empty()
        {
            let answered = result.starts_with("succeeded");
            let server = if answered {
                open.pop()
            } else {
                Some(open.remove(0))
            };
            let server = server.unwrap_or_default();
            let at = servers.iter().position(|known| known.0 == server);
            let at = at.unwrap_or_else(|| {
                servers.push((server, 0, 0));
                servers.len() - 1
            });
            *(if answered {
                &mut servers[at].1
            } else {
                &mut servers[at].2
            }) += 1;
        }
    }
    let line = |(server, ok, failed): (&str, u32, u32)| {
        let mark = if failed == 0 { "[+]" } else { "[!]" };
        format!("{mark} Discord media server {server}: {ok} connected, {failed} without a reply")
    };
    let unreachable = servers.iter().any(|&(_, ok, failed)| ok == 0 && failed > 0);
    let mut lines: Vec<String> = servers.into_iter().map(line).collect();
    if unreachable {
        lines.push(REGION_ADVICE.to_string());
    }
    lines
}

/// The status alone is not enough. Reject error pages and truncated public PNGs.
pub fn avatar_ok(status: u16, body: &[u8]) -> bool {
    status == 200
        && body.starts_with(b"\x89PNG\r\n\x1a\n")
        && body.ends_with(b"\0\0\0\0IEND\xaeB`\x82")
}

const BRIDGE: &str = "http://127.0.0.1:44380/";
const UPDATE_HOST: &str = "updates.discord.com";
const TRACE_ADDRESSES: [Ipv4Addr; 2] = [Ipv4Addr::new(1, 1, 1, 1), Ipv4Addr::new(1, 0, 0, 1)];
const TYPE_TXT: u8 = 16;
/// Tried on a host where the best method uses urgent bytes and fails.
const WITHOUT_OOB: [Method; 13] = [
    Method::Manual(Mode::SplitSni),
    Method::Manual(Mode::Split2),
    Method::Manual(Mode::TlsRec),
    Method::Manual(Mode::TlsRecMid),
    Method::Manual(Mode::TlsRec2),
    Method::Manual(Mode::SplitDis),
    Method::Manual(Mode::DisorderTls),
    Method::Manual(Mode::DisorderSni),
    Method::Manual(Mode::Disorder),
    Method::Manual(Mode::RecFrag),
    Method::Manual(Mode::Multi),
    Method::Manual(Mode::Frag),
    Method::Plain,
];

/// The host whose methods are compared, and every host that then has to answer.
fn hosts(service: Service) -> &'static [&'static str] {
    match service {
        Service::YouTube => &["www.youtube.com", "i.ytimg.com", "youtubei.googleapis.com"],
        Service::Kick => &["kick.com", "api.kick.com", "files.kick.com"],
        Service::Twitch => &["www.twitch.tv", "gql.twitch.tv", "usher.ttvnw.net"],
        Service::FiveM => &[
            "fivem.net",
            "servers-frontend.fivem.net",
            "runtime.fivem.net",
        ],
        Service::Discord => &[
            "discord.com",
            "updates.discord.com",
            "stable.dl2.discordapp.net",
            "gateway.discord.gg",
            "cdn.discordapp.com",
            "media.discordapp.net",
        ],
        Service::Roblox => &["www.roblox.com", "auth.roblox.com", "gamejoin.roblox.com"],
        Service::Wattpad => &["www.wattpad.com", "api.wattpad.com", "img.wattpad.com"],
    }
}

/// The same unsigned object request returns 403 both for normal access control
/// and for a regional refusal. Never treat a generic failure as a location block.
pub fn attachment_restricted((status, body): &(u16, Vec<u8>)) -> bool {
    *status == 403
        && String::from_utf8_lossy(body)
            .to_ascii_lowercase()
            .contains("not available in your location")
}

pub fn attachment_route_usable(response: &(u16, Vec<u8>)) -> bool {
    let (status, body) = response;
    let xml = String::from_utf8_lossy(body);
    *status == 403
        && !attachment_restricted(response)
        && xml.contains("<Code>AccessDenied</Code>")
        && xml.contains("Anonymous caller does not have storage.objects.get access")
}

/// The check never sends a file or a signed URL. An anonymous 403 alone is normal.
pub fn attachment_report(reply: Option<(u16, Vec<u8>)>) -> (&'static str, bool) {
    match reply {
        Some(ref response) if attachment_restricted(response) => (
            "[!] Discord uploads may fail. Google Storage says the service is unavailable in your location. Try a different network.",
            true,
        ),
        Some((429 | 500..=599, _)) => (
            "[!] The Discord attachment server is busy or unavailable. Try again later.",
            true,
        ),
        Some(_) => (
            "[i] Discord attachment server responded. No file was uploaded.",
            false,
        ),
        None => (
            "[!] Could not reach the Discord attachment server. Check your connection and try again.",
            true,
        ),
    }
}

/// What the caller knows about this computer.
#[derive(Clone, Debug)]
pub struct Setup {
    pub services: Vec<Service>,
    /// Windows offers TLS 1.3 itself (build 20348 or later).
    pub system_tls13: bool,
    /// `%LOCALAPPDATA%\Discord\phoenix\logs\discord-desktop.log` exists.
    pub phoenix: bool,
    pub x64: bool,
    /// Also check the Discord updater and the installation, which the original's script did
    /// after its program had tested the services.
    pub script_checks: bool,
}

/// The TLS versions a probe offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tls {
    /// What Windows offers by default.
    System,
    Tls12,
    /// With our own client where Windows has no TLS 1.3.
    Tls13,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Print(String),
    /// Ask every resolver in `RESOLVERS` for the A records of `host` at once.
    QueryResolvers {
        host: &'static str,
    },
    /// Use this resolver first from now on.
    PreferResolver(usize),
    /// `GET https://{address}/cdn-cgi/trace`, 2500 ms, no proxy.
    Trace {
        address: Ipv4Addr,
    },
    /// Resolve TXT records, with `txt_query` and `parse_txt`.
    QueryTxt {
        name: String,
    },
    Resolve {
        host: &'static str,
    },
    /// One `HEAD /` request.
    Probe {
        host: &'static str,
        address: Ipv4Addr,
        method: Method,
        tls: Tls,
    },
    /// Probe every manual method at the same time.
    ProbeAll {
        host: &'static str,
        address: Ipv4Addr,
        tls: Tls,
    },
    /// Write the new global method to the file.
    Save(Mode),
    CheckProxy,
    CheckBridge,
    /// GET with no proxy and no redirects, 15 s to connect and 8 s per read.
    Request {
        url: String,
    },
    ReadInstallState,
    /// The exit code: 0 or 6.
    Done(u8),
}

/// What stands between the updater and the proxy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProxyState {
    Ready,
    Stopped,
    NotListening,
    /// The update host does not resolve to this computer.
    NotRouted,
    Unknown,
}

/// The end of a manifest request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    /// A response with its status and the manifest fields `full.host_version` and `full.url`.
    Response {
        status: u16,
        host_version: Option<String>,
        url: Option<String>,
    },
    /// No response. The text names the failure.
    Failed(String),
    /// The response could not be read or decoded.
    Unreadable,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServiceState {
    NotInstalled,
    NeedsRepair { state: String, startup: String },
    Running,
    NotListening { state: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstallState {
    pub service: ServiceState,
    /// What holds port 443, if something else does.
    pub blocker: Option<String>,
    pub conflicts: Vec<String>,
    /// The saved note of the last failed installation.
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Start,
    Next,
    /// For each resolver in order, how long it took to give an address, or `None`.
    Resolvers(Vec<Option<u32>>),
    Trace(Option<String>),
    Txt(Option<Vec<String>>),
    Resolved(Option<Vec<Ipv4Addr>>),
    Probed(Probe),
    ProbedAll(Vec<(Mode, Probe)>),
    Proxy(ProxyState),
    Bridge(bool),
    Reply(Reply),
    /// `None` if it could not be read.
    Install(Option<InstallState>),
}

#[derive(Clone, Debug)]
enum Stage {
    Idle,
    Resolvers,
    Trace(usize),
    Origin,
    Owner(String),
    Main,
    Plain,
    All,
    Confirm(Mode),
    Host,
    First,
    Last,
    Fallback(usize),
    Proxy,
    CompareDns,
    /// The probes of the comparison done so far.
    Compare(Ipv4Addr, Vec<Probe>),
    Bridge,
    BridgeReply,
    SystemReply,
    Install,
}

#[derive(Debug)]
pub struct Diagnose {
    setup: Setup,
    queue: VecDeque<Action>,
    stage: Stage,
    /// The position of the service under test.
    service: usize,
    addresses: Vec<Ipv4Addr>,
    address: usize,
    tls: Tls,
    probes: Vec<(Mode, Probe)>,
    passed: Vec<(Mode, u32)>,
    best: Mode,
    host: usize,
    host_addresses: Vec<Ipv4Addr>,
    bad: usize,
    /// How the best method failed on this host, shown if no fallback works either.
    host_failure: Probe,
    without_cloudflare: bool,
    preferred: Option<Mode>,
    failed: usize,
    bridge_works: bool,
    code: u8,
}

impl Diagnose {
    pub fn new(mut setup: Setup) -> Self {
        if setup.services.is_empty() {
            setup.services = vec![Service::Discord, Service::Roblox];
        }
        // The services are always tested in this order.
        setup.services = Service::ALL
            .into_iter()
            .filter(|service| setup.services.contains(service))
            .collect();
        Self {
            setup,
            queue: VecDeque::new(),
            stage: Stage::Idle,
            service: 0,
            addresses: Vec::new(),
            address: 0,
            tls: Tls::System,
            probes: Vec::new(),
            passed: Vec::new(),
            best: Mode::SplitSni,
            host: 0,
            host_addresses: Vec::new(),
            bad: 0,
            host_failure: Probe::Blocked,
            without_cloudflare: false,
            preferred: None,
            failed: 0,
            bridge_works: false,
            code: 0,
        }
    }

    pub fn next(&mut self, event: Event, methods: &mut MethodState) -> Action {
        if event != Event::Next {
            self.handle(event, methods.method);
        }
        let action = self.queue.pop_front().unwrap_or(Action::Done(self.code));
        // Only here does anything change, so a cancelled test saves nothing more.
        if let Action::Save(method) = action {
            methods.method = method;
        }
        action
    }

    fn print(&mut self, line: impl Into<String>) {
        self.queue.push_back(Action::Print(line.into()));
    }

    fn ask(&mut self, stage: Stage, action: Action) {
        self.stage = stage;
        self.queue.push_back(action);
    }

    fn handle(&mut self, event: Event, saved: Mode) {
        match (std::mem::replace(&mut self.stage, Stage::Idle), event) {
            (_, Event::Start) => {
                self.print("# Internet and DNS");
                let host = test_host(&self.setup.services);
                self.ask(Stage::Resolvers, Action::QueryResolvers { host });
            }
            (Stage::Resolvers, Event::Resolvers(times)) => self.resolvers(&times),
            (Stage::Trace(at), Event::Trace(trace)) => self.trace(at, trace),
            (Stage::Origin, Event::Txt(records)) => {
                let first = records.as_deref().and_then(<[String]>::first);
                let asn = first.and_then(|text| text.split('|').next()?.trim().split(' ').next());
                match asn {
                    Some(asn) => {
                        let name = format!("AS{asn}.asn.cymru.com");
                        self.ask(Stage::Owner(asn.to_owned()), Action::QueryTxt { name });
                    }
                    None => self.provider(None),
                }
            }
            (Stage::Owner(asn), Event::Txt(records)) => {
                let first = records.as_deref().and_then(<[String]>::first);
                let owner = first.and_then(|text| text.rsplit('|').next());
                self.provider(Some(match owner {
                    Some(owner) => format!("{} (AS{asn})", owner.trim()),
                    None => format!("AS{asn}"),
                }));
            }
            (Stage::Main, Event::Resolved(addresses)) => self.main_resolved(addresses),
            (Stage::Plain, Event::Probed(result)) => self.plain(result),
            (Stage::All, Event::ProbedAll(probes)) => {
                self.passed = probes
                    .iter()
                    .filter_map(|&(method, probe)| match probe {
                        Probe::Passed(ms) => Some((method, ms)),
                        _ => None,
                    })
                    .collect();
                self.probes = probes;
                self.confirm();
            }
            (Stage::Confirm(method), Event::Probed(result)) => {
                if matches!(result, Probe::Passed(_)) {
                    self.best = method;
                    self.connectivity();
                } else {
                    self.passed.retain(|&(passed, _)| passed != method);
                    self.confirm();
                }
            }
            (Stage::Host, Event::Resolved(addresses)) => {
                self.host_addresses = addresses.unwrap_or_default();
                match self.host_addresses.first() {
                    Some(&first) => {
                        let probe = self.host_probe(first, Method::Manual(self.best));
                        self.ask(Stage::First, probe);
                    }
                    None => self.host_done(Probe::NoConnect, None),
                }
            }
            (Stage::First, Event::Probed(result)) => {
                match self.host_addresses.last() {
                    Some(&last)
                        if !matches!(result, Probe::Passed(_)) && self.host_addresses.len() > 1 =>
                    {
                        let probe = self.host_probe(last, Method::Manual(self.best));
                        self.ask(Stage::Last, probe);
                    }
                    _ => self.without_oob(result),
                };
            }
            (Stage::Last, Event::Probed(result)) => self.without_oob(result),
            (Stage::Fallback(at), Event::Probed(result)) => match result {
                Probe::Passed(_) => self.host_done(result, Some(WITHOUT_OOB[at])),
                // The line shows how the best method failed, not the fallback.
                _ => match WITHOUT_OOB.get(at + 1) {
                    Some(&method) => self.fall_back(at + 1, method),
                    None => self.host_done(self.host_failure, None),
                },
            },
            (Stage::Proxy, Event::Proxy(state)) => self.proxy(state),
            (Stage::CompareDns, Event::Resolved(addresses)) => {
                match addresses.as_deref().and_then(<[Ipv4Addr]>::first) {
                    Some(&address) => self.compare(address, Vec::new(), saved),
                    None => {
                        self.print("[i] No DNS response.");
                        self.ask(Stage::Bridge, Action::CheckBridge);
                    }
                }
            }
            (Stage::Compare(address, mut probes), Event::Probed(result)) => {
                probes.push(result);
                self.compare(address, probes, saved);
            }
            (Stage::Bridge, Event::Bridge(ready)) => {
                if ready {
                    self.print(
                        "[i] Requesting update manifest · local TLS 1.3 bridge (127.0.0.1:44380)",
                    );
                    let url = self.manifest_url(BRIDGE);
                    self.ask(Stage::BridgeReply, Action::Request { url });
                } else {
                    self.system_request();
                }
            }
            (Stage::BridgeReply, Event::Reply(reply)) => self.bridge_reply(reply),
            (Stage::SystemReply, Event::Reply(reply)) => self.system_reply(reply),
            (Stage::Install, Event::Install(state)) => self.install_state(state),
            // An event that does not answer the last action changes nothing.
            (stage, _) => self.stage = stage,
        }
    }

    fn resolvers(&mut self, times: &[Option<u32>]) {
        let time = |index: usize| times.get(index).copied().flatten();
        for (index, resolver) in RESOLVERS.iter().enumerate() {
            self.print(match time(index) {
                Some(ms) => format!("[+] {}: {ms} ms", resolver.name),
                None => format!("[i] {}: no response", resolver.name),
            });
        }
        let first = (0..RESOLVERS.len()).find(|&index| time(index).is_some());
        match first {
            Some(index) => {
                self.queue.push_back(Action::PreferResolver(index));
                let cloudflare = RESOLVERS
                    .iter()
                    .enumerate()
                    .any(|(i, r)| r.family == Dns::Cloudflare && time(i).is_some());
                // The note follows the provider line, which needs more work first.
                self.without_cloudflare = !cloudflare;
                let address = TRACE_ADDRESSES[0];
                self.ask(Stage::Trace(0), Action::Trace { address });
            }
            None => self.provider(None),
        }
    }

    fn trace(&mut self, at: usize, trace: Option<String>) {
        let Some(trace) = trace else {
            match TRACE_ADDRESSES.get(at + 1) {
                Some(&address) => self.ask(Stage::Trace(at + 1), Action::Trace { address }),
                None => self.provider(None),
            }
            return;
        };
        let own = trace
            .split('\n')
            .filter_map(|line| line.strip_prefix("ip="))
            .next_back()
            .and_then(|ip| ip.trim().parse::<Ipv4Addr>().ok());
        match own {
            Some(ip) => {
                let [a, b, c, d] = ip.octets();
                let name = format!("{d}.{c}.{b}.{a}.origin.asn.cymru.com");
                self.ask(Stage::Origin, Action::QueryTxt { name });
            }
            None => self.provider(None),
        }
    }

    fn provider(&mut self, name: Option<String>) {
        let name = name.as_deref().unwrap_or("unknown");
        self.print(format!("[i] Provider: {name}"));
        if self.without_cloudflare {
            self.print(
                "[i] Cloudflare DNS is unavailable on this network. Using a fallback server.",
            );
        }
        self.start_service();
    }

    fn current(&self) -> Service {
        self.setup.services[self.service]
    }

    fn main_host(&self) -> &'static str {
        hosts(self.current())[0]
    }

    fn start_service(&mut self) {
        if self.service >= self.setup.services.len() {
            return self.results();
        }
        self.print(format!("# {} connection check", self.current().name()));
        let host = self.main_host();
        self.ask(Stage::Main, Action::Resolve { host });
    }

    fn service_done(&mut self, passed: bool) {
        self.failed += usize::from(!passed);
        self.service += 1;
        self.start_service();
    }

    fn main_resolved(&mut self, addresses: Option<Vec<Ipv4Addr>>) {
        let host = self.main_host();
        self.addresses = addresses.unwrap_or_default();
        let Some(&address) = self.addresses.first() else {
            self.print(format!(
                "[!] {host} could not be resolved. Check your internet connection."
            ));
            return self.service_done(false);
        };
        self.print("# Access check");
        let versions = if self.setup.system_tls13 {
            "TLS 1.2 / 1.3"
        } else {
            "TLS 1.2"
        };
        self.print(format!("[i] Windows test protocols: {versions}"));
        let probe = Action::Probe {
            host,
            address,
            method: Method::Plain,
            tls: Tls::System,
        };
        self.ask(Stage::Plain, probe);
    }

    fn plain(&mut self, result: Probe) {
        let host = self.main_host();
        if result == Probe::NoConnect && self.addresses.len() == 1 {
            self.print(format!("[!] {host} is unreachable."));
            return self.service_done(false);
        }
        self.print(match result {
            Probe::Passed(ms) => {
                format!("[i] {host} appears unrestricted on this network ({ms} ms).")
            }
            _ => format!("[i] {host} direct HTTPS test failed. Trying other methods."),
        });
        self.print("# Methods");
        self.tls = Tls::System;
        self.address = 0;
        self.probe_all();
    }

    fn probe_all(&mut self) {
        let probe = Action::ProbeAll {
            host: self.main_host(),
            address: self.addresses[self.address],
            tls: self.tls,
        };
        self.ask(Stage::All, probe);
    }

    /// Confirms the best result with a second probe, or moves on.
    fn confirm(&mut self) {
        if let Some(method) = pick_best(&self.passed, |_| true) {
            let probe = Action::Probe {
                host: self.main_host(),
                address: self.addresses[self.address],
                method: Method::Manual(method),
                tls: self.tls,
            };
            return self.ask(Stage::Confirm(method), probe);
        }
        let limit = if self.tls == Tls::System { 5 } else { 3 };
        self.address += 1;
        if self.address < self.addresses.len().min(limit) {
            if self.tls == Tls::System {
                self.print(format!(
                    "[i] Trying methods on the next DNS address ({}/{}).",
                    self.address + 1,
                    self.addresses.len()
                ));
            }
            return self.probe_all();
        }
        if self.tls == Tls::System && !self.setup.system_tls13 {
            self.print(
                "[i] The Windows 10 test client only supports TLS 1.2, which failed here. \
                 Testing TLS 1.3 as used by browsers and Discord.",
            );
            self.tls = Tls::Tls13;
            self.address = 0;
            return self.probe_all();
        }
        self.method_lines();
        self.print("# Results");
        self.print(
            "[!] No method worked on this network. Copy the report and share it on GitHub so \
             we can investigate.",
        );
        self.service_done(false);
    }

    /// The results of the last round of probes, one line for every method.
    fn method_lines(&mut self) {
        for &method in strategies() {
            let probe = self.probes.iter().find(|&&(m, _)| m == method);
            let probe = probe.map_or(Probe::Blocked, |&(_, probe)| probe);
            let marker = match probe {
                Probe::Passed(_) => "[+]",
                _ => "[i]",
            };
            self.print(format!(
                "{marker} {}: {}",
                method.name(),
                result_text(probe)
            ));
        }
    }

    fn connectivity(&mut self) {
        self.method_lines();
        let kind = match self.tls {
            Tls::Tls13 => "TLS 1.3",
            _ => "HTTPS",
        };
        self.print(format!(
            "# {kind} connectivity tests ({})",
            self.best.name()
        ));
        self.host = 0;
        self.bad = 0;
        self.resolve_host();
    }

    fn resolve_host(&mut self) {
        let list = hosts(self.current());
        if let Some(&host) = list.get(self.host) {
            return self.ask(Stage::Host, Action::Resolve { host });
        }
        let name = self.current().name();
        let bad = self.bad;
        if bad == 0 {
            self.preferred.get_or_insert(self.best);
            let kind = match self.tls {
                Tls::Tls13 => "TLS 1.3",
                _ => "HTTPS",
            };
            self.print(format!(
                "[+] {name} {kind} tests passed. Method: {}",
                self.best.name()
            ));
        } else {
            self.print(format!("[!] {name} · {bad} addresses unreachable."));
        }
        self.service_done(bad == 0);
    }

    fn host_probe(&self, address: Ipv4Addr, method: Method) -> Action {
        Action::Probe {
            host: hosts(self.current())[self.host],
            address,
            method,
            tls: self.tls,
        }
    }

    fn without_oob(&mut self, result: Probe) {
        if !matches!(result, Probe::Passed(_)) && self.best.name().contains("oob") {
            self.host_failure = result;
            self.fall_back(0, WITHOUT_OOB[0]);
        } else {
            self.host_done(result, None);
        }
    }

    fn fall_back(&mut self, at: usize, method: Method) {
        let probe = self.host_probe(self.host_addresses[0], method);
        self.ask(Stage::Fallback(at), probe);
    }

    fn host_done(&mut self, result: Probe, fallback: Option<Method>) {
        let passed = matches!(result, Probe::Passed(_));
        self.bad += usize::from(!passed);
        let marker = if passed { "[+]" } else { "[!]" };
        let note = fallback.map_or(String::new(), |method| format!(" ({})", method.name()));
        self.print(format!(
            "{marker} {} · {}: {}{note}",
            self.current().name(),
            hosts(self.current())[self.host],
            result_text(result)
        ));
        self.host += 1;
        self.resolve_host();
    }

    fn results(&mut self) {
        self.print("# Results");
        self.print(
            "[i] Times in ms include TCP, TLS and the HTTPS response. Game and voice chat \
             latency are measured separately.",
        );
        // The first service that passed fully decides, even if another one failed.
        if let Some(method) = self.preferred {
            self.queue.push_back(Action::Save(method));
        }
        match self.failed {
            0 => self.print("[+] All selected services passed the HTTPS tests."),
            failed => self.print(format!(
                "[!] {failed} service checks failed. Share the report to help us investigate."
            )),
        }
        self.code = if self.failed == 0 { 0 } else { 6 };
        if self.setup.services.contains(&Service::Wattpad) {
            self.print(
                "[i] The Wattpad test checks the HTTP response. Check sign-in and content \
                 separately.",
            );
        }
        let discord = self.setup.services.contains(&Service::Discord);
        if discord {
            self.print(
                "[i] This test cannot confirm whether Discord starts or updates. Check the log \
                 for live connection errors.",
            );
        }
        if !self.setup.script_checks {
            return;
        }
        if discord {
            self.print("# Discord desktop update");
            self.ask(Stage::Proxy, Action::CheckProxy);
        } else {
            self.ask(Stage::Install, Action::ReadInstallState);
        }
    }

    fn proxy(&mut self, state: ProxyState) {
        let problem = match state {
            ProxyState::Ready => {
                let host = UPDATE_HOST;
                return self.ask(Stage::CompareDns, Action::Resolve { host });
            }
            ProxyState::Stopped => {
                "The VasleshKon proxy is stopped. Click Install or Start on the Status page."
            }
            ProxyState::NotListening => {
                "VasleshKon is running but not listening on local port 443. Check the log for \
                 startup errors."
            }
            ProxyState::NotRouted => {
                "The Discord update address does not point to VasleshKon. Select Discord on the \
                 Status page and click Repair."
            }
            ProxyState::Unknown => "Could not check the Discord update address.",
        };
        self.print(format!("[!] {problem}"));
        self.manifest_done(false);
    }

    /// Both TLS versions, straight to the server and through the local proxy, one at a time.
    fn compare(&mut self, server: Ipv4Addr, probes: Vec<Probe>, method: Mode) {
        let done = probes.len();
        if done < 4 {
            let (address, used) = match done % 2 {
                0 => (server, Method::Manual(method)),
                _ => (Ipv4Addr::LOCALHOST, Method::Plain),
            };
            let probe = Action::Probe {
                host: UPDATE_HOST,
                address,
                method: used,
                tls: if done < 2 { Tls::Tls12 } else { Tls::Tls13 },
            };
            return self.ask(Stage::Compare(server, probes), probe);
        }
        for (label, pair) in ["TLS 1.2", "TLS 1.3"].iter().zip(probes.chunks(2)) {
            let row = comparison_row(label, method, pair[0], pair[1]);
            self.print(format!("[i] {row}"));
        }
        self.ask(Stage::Bridge, Action::CheckBridge);
    }

    fn app_and_arch(&self) -> (&'static str, &'static str) {
        let app = if self.setup.phoenix { "phoenix" } else { "app" };
        let arch = if self.setup.x64 { "x64" } else { "x86" };
        (app, arch)
    }

    fn manifest_url(&self, base: &str) -> String {
        let (app, arch) = self.app_and_arch();
        format!(
            "{base}distributions/{app}/manifests/latest?install_id=0&channel=stable&\
             platform=win&arch={arch}"
        )
    }

    fn system_request(&mut self) {
        self.print("[i] Requesting update manifest · Windows HTTP · system TLS settings");
        let url = self.manifest_url(&format!("https://{UPDATE_HOST}/"));
        self.ask(Stage::SystemReply, Action::Request { url });
    }

    fn bridge_reply(&mut self, reply: Reply) {
        let (app, arch) = self.app_and_arch();
        let local = format!("{BRIDGE}_dl/");
        match reply {
            Reply::Failed(reason) => self.print(format!(
                "[!] Local TLS 1.3 bridge request failed ({app}, {arch}) · {reason}"
            )),
            Reply::Response { status, .. } if status >= 400 => self.print(format!(
                "[!] Local TLS 1.3 bridge request failed ({app}, {arch}) · HTTP {status}"
            )),
            reply if is_manifest(&reply, &local) => {
                self.bridge_works = true;
                self.print(format!(
                    "[+] Received the Discord update manifest through the local TLS 1.3 bridge \
                     ({app}, {arch})."
                ));
            }
            _ => self.print(format!(
                "[!] The local TLS 1.3 bridge returned an invalid update manifest ({app}, {arch})."
            )),
        }
        self.system_request();
    }

    fn system_reply(&mut self, reply: Reply) {
        let (app, arch) = self.app_and_arch();
        let reason = match reply {
            Reply::Failed(reason) => reason,
            Reply::Response { status, .. } if status >= 400 => format!("HTTP {status}"),
            Reply::Unreadable => {
                if !self.bridge_works {
                    self.print("[!] Could not read the Discord update response.");
                }
                return self.manifest_done(self.bridge_works);
            }
            reply => {
                let valid = is_manifest(&reply, "https://");
                self.print(if valid {
                    format!(
                        "[+] Received the Discord update manifest through the local proxy \
                         ({app}, {arch})."
                    )
                } else {
                    format!("[!] Discord returned an invalid update manifest ({app}, {arch}).")
                });
                return self.manifest_done(valid || self.bridge_works);
            }
        };
        self.print(if self.bridge_works {
            format!(
                "[i] System HTTPS update request failed ({reason}). The local TLS 1.3 bridge \
                 is working."
            )
        } else {
            format!("[!] Discord update request failed ({app}, {arch}) · {reason}")
        });
        self.manifest_done(self.bridge_works);
    }

    fn manifest_done(&mut self, works: bool) {
        if !works && self.code == 0 {
            self.code = 6;
        }
        self.ask(Stage::Install, Action::ReadInstallState);
    }

    fn install_state(&mut self, state: Option<InstallState>) {
        let Some(state) = state else {
            return;
        };
        self.print("# Installation status");
        self.print(match state.service {
            ServiceState::NotInstalled => "[i] Windows service not installed.".to_owned(),
            ServiceState::NeedsRepair { state, startup } => {
                format!("[i] Windows service needs repair (state: {state}, startup: {startup}).")
            }
            ServiceState::Running => "[+] Windows service running.".to_owned(),
            ServiceState::NotListening { state } => format!(
                "[i] Windows service installed but not listening on port 443 (state: {state})."
            ),
        });
        if let Some(blocker) = state.blocker {
            self.print(format!("[i] Port 443 is in use by: {blocker}"));
        }
        let mut conflicts: Vec<String> = Vec::new();
        for name in state.conflicts {
            if !conflicts.contains(&name) {
                conflicts.push(name);
            }
        }
        if !conflicts.is_empty() {
            self.print(format!("[i] Conflicting app: {}", conflicts.join(", ")));
        }
        if let Some(note) = state.note {
            self.print(format!("[i] Last installation error: {}", note.trim()));
        }
    }
}

/// One TLS version of the comparison: straight to the update host and through the local proxy.
pub fn comparison_row(label: &str, method: Mode, direct: Probe, local: Probe) -> String {
    format!(
        "{label} HEAD · direct test ({}, address 1): {} · local proxy: {}",
        method.name(),
        result_text(direct),
        result_text(local)
    )
}

fn result_text(probe: Probe) -> String {
    match probe {
        Probe::Passed(ms) => format!("working · {ms} ms"),
        Probe::NoConnect => "server unreachable".to_owned(),
        Probe::Blocked => "failed".to_owned(),
    }
}

/// A 200 response with a version and a download address under `base`.
fn is_manifest(reply: &Reply, base: &str) -> bool {
    let Reply::Response {
        status: 200,
        host_version: Some(version),
        url: Some(url),
    } = reply
    else {
        return false;
    };
    let under = url
        .get(..base.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(base));
    !version.is_empty() && under
}

/// Whether the proxy can serve the updater. `routed` says that the system resolves the update
/// host to this computer.
pub fn proxy_state(facts: &Facts, routed: bool) -> ProxyState {
    let (Ok(service), Ok(processes)) = (&facts.service, &facts.processes) else {
        return ProxyState::Unknown;
    };
    let legacy = processes.iter().any(|process| {
        process.name.eq_ignore_ascii_case("powershell")
            && process
                .command_line
                .as_ref()
                .is_ok_and(|line| line.to_ascii_lowercase().contains("vasleshkon-proxy.ps1"))
    });
    if !legacy && !service.as_ref().is_some_and(|service| service.pid > 0) {
        ProxyState::Stopped
    } else if !evaluate(facts).actions.can_stop {
        ProxyState::NotListening
    } else if !routed {
        ProxyState::NotRouted
    } else {
        ProxyState::Ready
    }
}

/// Whether the update bridge is listening.
pub fn bridge_ready(facts: &Facts) -> bool {
    evaluate(facts).bridge == Some(BridgeState::On)
}

/// The installation status that ends the report. `note` is the saved installation error.
pub fn install_state(facts: &Facts, note: Option<String>) -> Option<InstallState> {
    let registered = facts.service.as_ref().ok()?;
    let status = evaluate(facts);
    let service = match registered {
        None => ServiceState::NotInstalled,
        Some(service) => {
            let state = if service.running {
                "Running"
            } else {
                "Stopped"
            };
            let state = state.to_owned();
            if status.startup == Startup::NeedsRepair {
                let startup = if service.auto_start { "Auto" } else { "Manual" };
                ServiceState::NeedsRepair {
                    state,
                    startup: startup.to_owned(),
                }
            } else if status.actions.can_stop {
                ServiceState::Running
            } else {
                ServiceState::NotListening { state }
            }
        }
    };
    let blocker = port_blocker(facts).ok().flatten();
    Some(InstallState {
        service,
        blocker: blocker.map(|pid| process_label(facts, pid)),
        conflicts: conflicting(facts)
            .map(|found| found.name().to_owned())
            .collect(),
        note,
    })
}

/// A query for the TXT records of a name.
pub fn txt_query(name: &str, id: u16) -> Option<Vec<u8>> {
    let mut query = build_query(name, id)?;
    let kind = query.len().checked_sub(3)?;
    query[kind] = TYPE_TXT;
    Some(query)
}

/// The first string of each TXT record. The error is the DNS response code, with 2 for a packet
/// that is not a reply.
pub fn parse_txt(packet: &[u8]) -> Result<Vec<String>, u8> {
    // Names are skipped without following pointers, so nothing can loop.
    let skip_name = |mut at: usize| {
        while let Some(&length) = packet.get(at) {
            match length {
                0 => return at + 1,
                0xc0.. => return at + 2,
                _ => at += 1 + usize::from(length),
            }
        }
        at
    };
    if packet.len() < 12 || packet[2] & 0x80 == 0 {
        return Err(2);
    }
    let mut records = Vec::new();
    match packet[3] & 0x0f {
        0 => {}
        3 => return Ok(records),
        code => return Err(code),
    }
    let count = |at: usize| u16::from_be_bytes([packet[at], packet[at + 1]]);
    let mut at = 12;
    for _ in 0..count(4) {
        at = skip_name(at) + 4;
    }
    for _ in 0..count(6) {
        at = skip_name(at);
        let Some(&[kind_high, kind_low, _, _, _, _, _, _, high, low]) = packet.get(at..at + 10)
        else {
            break;
        };
        at += 10;
        let length = usize::from(u16::from_be_bytes([high, low]));
        let Some(data) = packet.get(at..at + length) else {
            break;
        };
        if u16::from_be_bytes([kind_high, kind_low]) == u16::from(TYPE_TXT)
            && let [size, text @ ..] = data
            && !text.is_empty()
        {
            let text = &text[..usize::from(*size).min(text.len())];
            records.push(
                text.iter()
                    .map(|&b| if b.is_ascii() { b as char } else { '?' })
                    .collect(),
            );
        }
        at += length;
    }
    Ok(records)
}
