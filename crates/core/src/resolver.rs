//! DNS rules (B-010, Windows profile). The caller sends the queries and owns the clock.

use std::collections::BTreeMap;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::time::Duration;

use crate::config::Dns;
use crate::methods::is_update_host;
use crate::services::Service;

pub const TYPE_A: u16 = 1;

/// How many more resolvers join the race in each round.
pub const WAVES: [usize; 4] = [1, 2, 2, 4];
pub const WAVE_WAIT: Duration = Duration::from_millis(400);
pub const LAST_WAVE_WAIT: Duration = Duration::from_millis(3000);
pub const QUERY_TIMEOUT: Duration = Duration::from_millis(2500);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Endpoint {
    /// DNS over HTTPS. The host is an IP literal, so no bootstrap lookup is needed.
    Https(&'static str),
    UnencryptedUdp(SocketAddrV4),
}

#[derive(Clone, Copy, Debug)]
pub struct Resolver {
    pub name: &'static str,
    pub family: Dns,
    pub endpoint: Endpoint,
}

const fn https(name: &'static str, family: Dns, url: &'static str) -> Resolver {
    Resolver {
        name,
        family,
        endpoint: Endpoint::Https(url),
    }
}

const fn quad9(name: &'static str, ip: [u8; 4]) -> Resolver {
    let [a, b, c, d] = ip;
    Resolver {
        name,
        family: Dns::Quad9,
        endpoint: Endpoint::UnencryptedUdp(SocketAddrV4::new(Ipv4Addr::new(a, b, c, d), 9953)),
    }
}

pub const RESOLVERS: [Resolver; 9] = [
    https(
        "Cloudflare 1.1.1.1",
        Dns::Cloudflare,
        "https://1.1.1.1/dns-query",
    ),
    https(
        "Cloudflare 1.0.0.1",
        Dns::Cloudflare,
        "https://1.0.0.1/dns-query",
    ),
    https(
        "Cloudflare 162.159.36.1",
        Dns::Cloudflare,
        "https://162.159.36.1/dns-query",
    ),
    https(
        "Cloudflare 162.159.46.1",
        Dns::Cloudflare,
        "https://162.159.46.1/dns-query",
    ),
    https("Google 8.8.8.8", Dns::Google, "https://8.8.8.8/dns-query"),
    https("Google 8.8.4.4", Dns::Google, "https://8.8.4.4/dns-query"),
    https(
        "AdGuard 94.140.14.140",
        Dns::AdGuard,
        "https://94.140.14.140/dns-query",
    ),
    quad9("Quad9 9.9.9.10 (port 9953)", [9, 9, 9, 10]),
    quad9("Quad9 149.112.112.10 (port 9953)", [149, 112, 112, 10]),
];

/// Known Discord anycast addresses, used when no resolver answers.
pub const DISCORD_FALLBACK: [Ipv4Addr; 5] = [
    Ipv4Addr::new(162, 159, 128, 233),
    Ipv4Addr::new(162, 159, 135, 232),
    Ipv4Addr::new(162, 159, 136, 232),
    Ipv4Addr::new(162, 159, 137, 232),
    Ipv4Addr::new(162, 159, 138, 232),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    /// Public addresses only. Empty means the name has none.
    pub ips: Vec<Ipv4Addr>,
    pub ttl: u32,
}

/// Whether a reply ends the race. Only an encrypted resolver is trusted to say "no address".
pub fn accepts(resolver: &Resolver, answer: &Answer) -> bool {
    !answer.ips.is_empty() || matches!(resolver.endpoint, Endpoint::Https(_))
}

/// A recursive query. DNS over HTTPS uses id 0. `None` if the name cannot be encoded.
pub fn build_query(host: &str, id: u16) -> Option<Vec<u8>> {
    let host = host.trim_end_matches('.');
    if host.len() > 253 || !host.is_ascii() {
        return None;
    }
    let mut query = id.to_be_bytes().to_vec();
    query.extend([1, 0, 0, 1, 0, 0, 0, 0, 0, 0]);
    for label in host.split('.') {
        if label.is_empty() || label.len() > 63 {
            return None;
        }
        query.push(label.len() as u8);
        query.extend(label.bytes());
    }
    query.extend([0, 0, TYPE_A as u8, 0, 1]);
    Some(query)
}

/// A UDP reply must carry the id of its query.
pub fn id_matches(query: &[u8], reply: &[u8]) -> bool {
    reply.len() >= 12 && query.get(..2) == reply.get(..2)
}

/// The offset after a name. Compression pointers are never followed, so they cannot loop.
fn skip_name(packet: &[u8], mut at: usize) -> usize {
    while let Some(&length) = packet.get(at) {
        match length {
            0 => return at + 1,
            0xc0.. => return at + 2,
            _ => at += 1 + usize::from(length),
        }
    }
    at
}

fn read_u16(packet: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([packet[at], packet[at + 1]])
}

/// The A records of a reply. A cut-off reply yields the complete records before the cut.
/// The error is the DNS response code, with 2 for a packet that is not a reply.
pub fn parse_answer(packet: &[u8]) -> Result<Answer, u8> {
    let mut answer = Answer {
        ips: Vec::new(),
        ttl: 300,
    };
    if packet.len() < 12 || packet[2] & 0x80 == 0 {
        return Err(2);
    }
    match packet[3] & 0x0f {
        0 => {}
        3 => return Ok(answer),
        code => return Err(code),
    }

    let mut at = 12;
    for _ in 0..read_u16(packet, 4) {
        at = skip_name(packet, at) + 4;
    }
    let mut first = true;
    for _ in 0..read_u16(packet, 6) {
        at = skip_name(packet, at);
        let Some(header) = packet.get(at..at + 10) else {
            break;
        };
        let kind = read_u16(header, 0);
        let ttl = i32::from_be_bytes([header[4], header[5], header[6], header[7]]);
        let length = usize::from(read_u16(header, 8));
        at += 10;
        let Some(data) = packet.get(at..at + length) else {
            break;
        };
        if kind == TYPE_A {
            if let &[a, b, c, d] = data
                && is_public(Ipv4Addr::new(a, b, c, d))
            {
                answer.ips.push(Ipv4Addr::new(a, b, c, d));
            }
            if first {
                answer.ttl = ttl.max(0) as u32;
                first = false;
            }
        }
        at += length;
    }
    Ok(answer)
}

fn is_routable(ip: Ipv4Addr) -> bool {
    let [a, b, ..] = ip.octets();
    !(matches!(a, 0 | 10 | 127 | 224..)
        || matches!(
            (a, b),
            (169, 254) | (172, 16..=31) | (192, 168) | (100, 64..=127)
        ))
}

/// Rejects local addresses and the ISP block page.
pub fn is_public(ip: Ipv4Addr) -> bool {
    is_routable(ip) && ip.octets()[..3] != [195, 175, 254]
}

/// The public address written into names like `name-128-116-1-1.roblox.com`.
pub fn embedded_address(host: &str) -> Option<Ipv4Addr> {
    let parts: Vec<_> = host.strip_suffix(".roblox.com")?.split('-').collect();
    let [name, octets @ ..] = parts.as_slice() else {
        return None;
    };
    if name.is_empty() || name.contains('.') || octets.len() != 4 {
        return None;
    }
    let mut ip = [0; 4];
    for (value, text) in ip.iter_mut().zip(octets) {
        if text.len() > 3 || !text.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        *value = text.parse().ok()?;
    }
    Some(Ipv4Addr::from(ip)).filter(|&ip| is_routable(ip))
}

fn service_of(host: &str) -> Service {
    if in_zone(host, "wattpad.com") {
        Service::Wattpad
    } else if host.ends_with("blox.com") {
        Service::Roblox
    } else {
        Service::Discord
    }
}

fn in_zone(host: &str, zone: &str) -> bool {
    host.strip_suffix(zone)
        .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
}

/// Whether a lower-case host belongs to a selected service. Wider than `Service::zones`:
/// the original also accepts all of blox.com and one legacy upload host.
pub fn is_allowed(host: &str, services: &[Service]) -> bool {
    const EXTRA: [&str; 2] = [
        "blox.com",
        "discord-attachments-uploads-prd.storage.googleapis.com",
    ];
    Service::ALL
        .into_iter()
        .flat_map(Service::zones)
        .chain(&EXTRA)
        .any(|zone| in_zone(host, zone))
        && services.contains(&service_of(host))
}

/// Answers one query of the local listener. `None` means the packet is ignored.
/// `resolve` is only called for voice hosts, which need their real addresses while the proxy
/// does not have all of their ports (`voice_proxied`).
pub fn answer_query(
    query: &[u8],
    services: &[Service],
    voice_proxied: bool,
    resolve: impl FnOnce(&str) -> Option<Vec<Ipv4Addr>>,
) -> Option<Vec<u8>> {
    if query.len() < 17 || query[2] & 0x80 != 0 {
        return None;
    }
    let mut host = String::new();
    let mut at = 12;
    while let Some(&length) = query.get(at).filter(|&&length| length != 0) {
        let length = usize::from(length);
        if length > 63 || at + 1 + length >= query.len() {
            return None;
        }
        if !host.is_empty() {
            host.push('.');
        }
        host.extend(query[at + 1..at + 1 + length].iter().map(|&c| {
            if c.is_ascii() {
                c.to_ascii_lowercase() as char
            } else {
                '?'
            }
        }));
        at += 1 + length;
    }
    let question = query.get(..at + 5)?;

    let mut code = 0;
    let mut ips = Vec::new();
    if !is_allowed(&host, services) {
        code = 5; // REFUSED
    } else if read_u16(question, at + 1) == TYPE_A {
        if !voice_proxied && is_voice_host(&host) && host != "latency.discord.media" {
            match resolve(&host) {
                None => code = 2,
                Some(found) if found.is_empty() => code = 3,
                Some(found) => ips = found,
            }
        } else {
            ips.push(Ipv4Addr::LOCALHOST);
        }
    }
    ips.truncate(usize::from(u8::MAX));

    let mut reply = question.to_vec();
    reply[2] = 0x80 | (query[2] & 0x01);
    reply[3] = 0x80 | code;
    reply[4..12].copy_from_slice(&[0, 1, 0, ips.len() as u8, 0, 0, 0, 0]);
    for ip in ips {
        reply.extend([0xc0, 0x0c, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4]);
        reply.extend(ip.octets());
    }
    Some(reply)
}

/// Voice servers also use `status::VOICE_PORTS`.
pub fn is_voice_host(host: &str) -> bool {
    host.ends_with(".discord.media")
}

/// What to do before connecting to a host.
#[derive(Debug, PartialEq, Eq)]
pub enum Plan {
    Use(Vec<Ipv4Addr>),
    /// Use these expired addresses now and query in the background.
    UseAndRefresh(Vec<Ipv4Addr>),
    Query,
}

#[derive(Debug)]
struct Entry {
    ips: Vec<Ipv4Addr>,
    expires: Duration,
    refreshing: bool,
}

/// Cached addresses and the resolver that answered last.
#[derive(Debug)]
pub struct DnsState {
    preferred: usize,
    winner: usize,
    network: u64,
    entries: BTreeMap<String, Entry>,
}

impl DnsState {
    pub fn new(choice: Dns) -> Self {
        let preferred = RESOLVERS
            .iter()
            .position(|resolver| resolver.family == choice)
            .unwrap_or(0);
        Self {
            preferred,
            winner: preferred,
            network: 0,
            entries: BTreeMap::new(),
        }
    }

    /// Indexes into `RESOLVERS`: the last winner, the preferred family, then the rest.
    pub fn resolver_order(&self) -> Vec<usize> {
        let family = RESOLVERS[self.preferred].family;
        let mut order: Vec<usize> = (0..RESOLVERS.len()).collect();
        order.sort_by_key(|&index| (index != self.winner, RESOLVERS[index].family != family));
        order
    }

    /// Read this before a query and hand it back to `finish`.
    pub fn network(&self) -> u64 {
        self.network
    }

    /// Puts a resolver first, as the connection test does with the first one that answers it.
    pub fn prefer(&mut self, index: usize) {
        if index < RESOLVERS.len() {
            self.winner = index;
        }
    }

    pub fn network_changed(&mut self) {
        self.network += 1;
        self.winner = self.preferred;
        self.entries.clear();
    }

    pub fn plan(&mut self, host: &str, now: Duration) -> Plan {
        if let Some(ip) = embedded_address(host) {
            return Plan::Use(vec![ip]);
        }
        let Some(entry) = self.entries.get_mut(host) else {
            return Plan::Query;
        };
        if entry.expires > now {
            Plan::Use(entry.ips.clone())
        } else if is_update_host(host) {
            Plan::Query
        } else if entry.refreshing {
            Plan::Use(entry.ips.clone())
        } else {
            entry.refreshing = true;
            Plan::UseAndRefresh(entry.ips.clone())
        }
    }

    /// Ends a query with the winning resolver and its answer, or `None` if nobody answered.
    /// Returns the addresses to connect to. Addresses from an earlier network are discarded.
    pub fn finish(
        &mut self,
        host: &str,
        reply: Option<(usize, Answer)>,
        network: u64,
        now: Duration,
    ) -> Option<Vec<Ipv4Addr>> {
        if let Some((winner, answer)) = reply {
            self.winner = winner;
            // A negative answer is passed on but not cached.
            if answer.ips.is_empty() {
                return Some(answer.ips);
            }
            if network == self.network {
                let lifetime = Duration::from_secs(answer.ttl.clamp(60, 1800).into());
                let entry = Entry {
                    ips: answer.ips.clone(),
                    expires: now + lifetime,
                    refreshing: false,
                };
                self.entries.insert(host.to_owned(), entry);
                return Some(answer.ips);
            }
        }
        if let Some(entry) = self.entries.get_mut(host) {
            entry.refreshing = false;
        }
        (service_of(host) == Service::Discord && !is_voice_host(host))
            .then(|| DISCORD_FALLBACK.to_vec())
    }

    /// Drops the entry that supplied addresses which all failed, unless it has been replaced.
    pub fn forget(&mut self, host: &str, ips: &[Ipv4Addr]) {
        if self.entries.get(host).is_some_and(|entry| entry.ips == ips) {
            self.entries.remove(host);
        }
    }
}
