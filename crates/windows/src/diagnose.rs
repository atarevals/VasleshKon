//! Runs the connection test (B-016) that `vk_core::diagnose` describes. It starts nothing and
//! binds no port.

use std::fs;
use std::io::{self, ErrorKind};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, ToSocketAddrs};
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;
use vk_core::config::{Dns, Mode};
use vk_core::diagnose::{
    Action, Diagnose, Event, Reply, Setup, Tls, bridge_ready, comparison_row, install_state,
    proxy_state,
};
use vk_core::discord::BODY_LIMIT;
use vk_core::methods::{Method, MethodState, parse_saved, strategies};
use vk_core::ports::Observer;
use vk_core::resolver::{DnsState, Plan, RESOLVERS};
use vk_core::services::Service;
use vk_core::session::Probe;
use vk_core::status::Facts;

use crate::backend::save_method;
use crate::lookup::{Resolvers, Times, http_fetch, https_fetch};
use crate::observe::WindowsObserver;
use crate::tls::{TlsClient, Versions};

const TRACE_TIMES: Times = Times {
    whole: Duration::from_millis(2500),
    read: Duration::from_millis(2500),
};
const MANIFEST_TIMES: Times = Times {
    whole: Duration::from_secs(15),
    read: Duration::from_secs(8),
};
const TRACE_LIMIT: usize = 4096;

/// The system's resolver.
type Resolve = Box<dyn Fn(&str) -> Vec<Ipv4Addr> + Send + Sync>;

/// What the test reaches. Tests replace all of it.
pub struct Reach {
    pub tls: TlsClient,
    pub resolvers: Resolvers,
    /// The configured resolver family.
    pub dns: Dns,
    /// The folder of the saved method.
    pub data: PathBuf,
    /// The note a failed installation leaves.
    pub note: PathBuf,
    pub facts: Box<dyn Fn() -> Facts + Send + Sync>,
    /// The system's resolver, as the Discord updater asks it.
    pub system_resolve: Resolve,
    /// Where a connection meant for an address really goes: the same address outside tests.
    pub route: Box<dyn Fn(SocketAddrV4) -> SocketAddrV4 + Send + Sync>,
}

impl Reach {
    pub fn real(dns: Dns, data: PathBuf, note: PathBuf) -> io::Result<Self> {
        let tls = TlsClient::new()?;
        let observer = WindowsObserver::from_env().map_err(io::Error::other)?;
        Ok(Self {
            resolvers: Resolvers::new(tls.clone()),
            tls,
            dns,
            data,
            note,
            facts: Box::new(move || observer.observe()),
            system_resolve: Box::new(|host| {
                let found = (host, 443).to_socket_addrs().into_iter().flatten();
                found
                    .filter_map(|address| match address {
                        SocketAddr::V4(v4) => Some(*v4.ip()),
                        SocketAddr::V6(_) => None,
                    })
                    .collect()
            }),
            route: Box::new(|address| address),
        })
    }
}

/// The facts of this computer that the test prints about.
pub fn setup(services: Vec<Service>) -> Setup {
    let phoenix = std::env::var_os("LOCALAPPDATA").is_some_and(|folder| {
        let log = r"Discord\phoenix\logs\discord-desktop.log";
        PathBuf::from(folder).join(log).is_file()
    });
    Setup {
        services,
        // Our own client offers TLS 1.3 on every Windows.
        system_tls13: true,
        phoenix,
        x64: cfg!(target_pointer_width = "64"),
        script_checks: true,
    }
}

/// Runs the test, giving `print` each line as it is known. Returns the exit code, or `None`
/// once `print` returns false, which cancels.
pub fn run(reach: &Reach, setup: Setup, mut print: impl FnMut(&str) -> bool) -> Option<u8> {
    let mut test = Diagnose::new(setup);
    let mut methods = MethodState::default();
    let saved = fs::read(reach.data.join("VasleshKon-strategy.txt"));
    if let Some(method) = saved.ok().and_then(|bytes| parse_saved(&bytes)) {
        methods.method = method;
    }
    let mut dns = DnsState::new(reach.dns);
    let started = Instant::now();
    let mut event = Event::Start;
    loop {
        event = match test.next(event, &mut methods) {
            Action::Done(code) => return Some(code),
            Action::Print(line) => {
                if !print(&line) {
                    return None;
                }
                Event::Next
            }
            Action::PreferResolver(index) => {
                dns.prefer(index);
                Event::Next
            }
            // As in the original, a failed write does not fail the test.
            Action::Save(method) => {
                let _ = save_method(&reach.data, method);
                Event::Next
            }
            Action::QueryResolvers { host } => Event::Resolvers(time_resolvers(reach, host)),
            Action::Trace { address } => Event::Trace(trace(reach, address)),
            Action::QueryTxt { name } => {
                let found = reach.resolvers.lookup_txt(&name, &dns.resolver_order());
                Event::Txt(found.map(|(_, records)| records))
            }
            Action::Resolve { host } => {
                Event::Resolved(resolve(reach, &mut dns, host, started.elapsed()))
            }
            Action::Probe {
                host,
                address,
                method,
                tls,
            } => Event::Probed(probe(reach, host, address, method, tls)),
            Action::ProbeAll { host, address, tls } => {
                Event::ProbedAll(probe_all(reach, host, address, tls))
            }
            Action::CheckProxy => {
                let routed = (reach.system_resolve)("updates.discord.com")
                    .iter()
                    .any(Ipv4Addr::is_loopback);
                Event::Proxy(proxy_state(&(reach.facts)(), routed))
            }
            Action::CheckBridge => Event::Bridge(bridge_ready(&(reach.facts)())),
            Action::Request { url } => Event::Reply(request(reach, &url)),
            Action::ReadInstallState => {
                let note = fs::read_to_string(&reach.note).ok();
                Event::Install(install_state(&(reach.facts)(), note))
            }
        };
    }
}

/// `--update-tls`: TLS 1.2 and 1.3 to the update host, straight and through the local proxy.
pub fn update_tls(reach: &Reach) -> Vec<String> {
    let host = "updates.discord.com";
    let mut dns = DnsState::new(reach.dns);
    let addresses = resolve(reach, &mut dns, host, Duration::ZERO);
    let Some(&server) = addresses.as_deref().and_then(<[Ipv4Addr]>::first) else {
        return vec!["No DNS response.".to_owned()];
    };
    // The original reads no saved method in this role.
    let method = Mode::SplitSni;
    [("TLS 1.2", Tls::Tls12), ("TLS 1.3", Tls::Tls13)]
        .map(|(label, tls)| {
            let direct = probe(reach, host, server, Method::Manual(method), tls);
            let local = probe(reach, host, Ipv4Addr::LOCALHOST, Method::Plain, tls);
            comparison_row(label, method, direct, local)
        })
        .to_vec()
}

/// Asks every resolver on its own, all at once.
fn time_resolvers(reach: &Reach, host: &str) -> Vec<Option<u32>> {
    thread::scope(|scope| {
        let asked: Vec<_> = (0..RESOLVERS.len())
            .map(|index| {
                scope.spawn(move || {
                    let start = Instant::now();
                    let (_, answer) = reach.resolvers.lookup(host, &[index])?;
                    let time = start.elapsed().as_millis() as u32;
                    (!answer.ips.is_empty()).then_some(time)
                })
            })
            .collect();
        asked
            .into_iter()
            .map(|thread| thread.join().ok().flatten())
            .collect()
    })
}

fn resolve(reach: &Reach, dns: &mut DnsState, host: &str, now: Duration) -> Option<Vec<Ipv4Addr>> {
    match dns.plan(host, now) {
        // A test is too short to be worth refreshing in the background.
        Plan::Use(ips) | Plan::UseAndRefresh(ips) => Some(ips),
        Plan::Query => {
            let network = dns.network();
            let reply = reach.resolvers.lookup(host, &dns.resolver_order());
            dns.finish(host, reply, network, now)
        }
    }
}

fn probe(reach: &Reach, host: &str, address: Ipv4Addr, method: Method, tls: Tls) -> Probe {
    let versions = match tls {
        Tls::System => Versions::Tls12And13,
        Tls::Tls12 => Versions::Tls12,
        Tls::Tls13 => Versions::Tls13,
    };
    let address = (reach.route)(SocketAddrV4::new(address, 443));
    reach.tls.probe(host, address, method, versions)
}

fn probe_all(reach: &Reach, host: &str, address: Ipv4Addr, tls: Tls) -> Vec<(Mode, Probe)> {
    thread::scope(|scope| {
        let probes: Vec<_> = strategies()
            .iter()
            .map(|&mode| {
                let method = Method::Manual(mode);
                let thread = scope.spawn(move || probe(reach, host, address, method, tls));
                (mode, thread)
            })
            .collect();
        probes
            .into_iter()
            .map(|(mode, thread)| (mode, thread.join().unwrap_or(Probe::Blocked)))
            .collect()
    })
}

fn trace(reach: &Reach, address: Ipv4Addr) -> Option<String> {
    let name = address.to_string();
    let request =
        format!("GET /cdn-cgi/trace HTTP/1.1\r\nHost: {name}\r\nConnection: close\r\n\r\n");
    let server = (reach.route)(SocketAddrV4::new(address, 443));
    let fetched = https_fetch(
        &reach.tls,
        server,
        &name,
        &request,
        TRACE_TIMES,
        TRACE_LIMIT,
    );
    match fetched {
        Ok((200, body)) => Some(String::from_utf8_lossy(&body).into_owned()),
        _ => None,
    }
}

/// A manifest request: plain to the bridge on this computer, over TLS to the update host.
fn request(reach: &Reach, url: &str) -> Reply {
    let (plain, rest) = match url.strip_prefix("http://") {
        Some(rest) => (true, rest),
        None => (false, url.trim_start_matches("https://")),
    };
    let Some((authority, path)) = rest.split_once('/') else {
        return Reply::Failed("RequestCanceled".to_owned());
    };
    let request = format!("GET /{path} HTTP/1.1\r\nHost: {authority}\r\nConnection: close\r\n\r\n");
    let fetched = if plain {
        let Ok(address) = authority.parse() else {
            return Reply::Failed("RequestCanceled".to_owned());
        };
        let address = (reach.route)(address);
        http_fetch(address, &request, MANIFEST_TIMES, BODY_LIMIT)
    } else {
        let Some(&address) = (reach.system_resolve)(authority).first() else {
            return Reply::Failed("NameResolutionFailure".to_owned());
        };
        let server = (reach.route)(SocketAddrV4::new(address, 443));
        https_fetch(
            &reach.tls,
            server,
            authority,
            &request,
            MANIFEST_TIMES,
            BODY_LIMIT,
        )
    };
    match fetched {
        Ok((200, body)) => manifest(&body),
        Ok((status, _)) => Reply::Response {
            status,
            host_version: None,
            url: None,
        },
        Err(error) => Reply::Failed(failure(&error).to_owned()),
    }
}

fn manifest(body: &[u8]) -> Reply {
    let Ok(json) = serde_json::from_slice::<Value>(body) else {
        return Reply::Unreadable;
    };
    let full = &json["full"];
    // The original only asks whether there is a version, whatever its shape.
    let version = &full["host_version"];
    let present = match version {
        Value::Null | Value::Bool(false) => false,
        Value::String(text) => !text.is_empty(),
        Value::Array(parts) => !parts.is_empty(),
        _ => true,
    };
    Reply::Response {
        status: 200,
        host_version: present.then(|| version.to_string()),
        url: full["url"].as_str().map(str::to_owned),
    }
}

/// The names .NET gives these failures, which support already knows.
fn failure(error: &io::Error) -> &'static str {
    match error.kind() {
        ErrorKind::TimedOut | ErrorKind::WouldBlock => "Timeout",
        ErrorKind::ConnectionRefused => "ConnectFailure",
        ErrorKind::InvalidData => "SecureChannelFailure",
        _ => "ReceiveFailure",
    }
}
