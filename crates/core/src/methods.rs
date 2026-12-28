//! Which bypass method to try next, and what is remembered about each host (B-013).
//! The caller owns the clock, the probes and the `v9:` file. `now` is any monotonic time.

use std::collections::HashMap;
use std::net::IpAddr;
use std::time::Duration;

use crate::config::Mode;
use crate::services::DISCORD_UPLOAD;

const STATE_PREFIX: &str = "v9:";
const DEAD_FOR: Duration = Duration::from_secs(60);
const EARLY_DROP: Duration = Duration::from_secs(2);

/// One connection attempt. `Plain` and `Packed` are never saved as global methods.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Plain,
    Packed,
    Manual(Mode),
}

impl Method {
    pub fn name(self) -> &'static str {
        match self {
            Self::Plain => "plain",
            Self::Packed => "packed",
            Self::Manual(mode) => mode.name(),
        }
    }
}

/// The manual methods in strategy order.
pub fn strategies() -> &'static [Mode] {
    &Mode::ALL[1..]
}

/// Measured latency plus a small penalty for OOB and fragmentation. Lower is better.
pub fn score(method: Mode, ms: u32) -> u32 {
    let oob = if method.name().contains("oob") { 25 } else { 0 };
    let fragments = match method {
        Mode::RecFrag | Mode::Multi => 10,
        Mode::Frag => 30,
        _ => 0,
    };
    ms + oob + fragments
}

/// Slow methods that are compared with the others even while they still work.
pub fn should_recheck(method: Mode) -> bool {
    matches!(method, Mode::RecFrag | Mode::Multi | Mode::Frag)
}

/// True when the candidate wins by more than ordinary timing noise.
pub fn prefer_measured(candidate: Mode, candidate_ms: u32, current: Mode, current_ms: u32) -> bool {
    score(candidate, candidate_ms) + 40 < score(current, current_ms)
}

/// The best scoring method that also passes a second probe. Equal scores keep strategy order.
pub fn pick_best(passed: &[(Mode, u32)], mut confirm: impl FnMut(Mode) -> bool) -> Option<Mode> {
    let mut ranked = passed.to_vec();
    ranked.sort_by_key(|&(method, ms)| (score(method, ms), method as usize));
    ranked
        .into_iter()
        .map(|(method, _)| method)
        .find(|&method| confirm(method))
}

pub fn is_voice_gateway(host: &str) -> bool {
    host.starts_with("c-") && host.ends_with(".discord.media")
}

pub fn uses_host_route(host: &str) -> bool {
    is_voice_gateway(host)
        || matches!(
            host,
            "media.discordapp.net"
                | "cdn.discordapp.com"
                | "images-ext-1.discordapp.net"
                | "images-ext-2.discordapp.net"
        )
}

pub fn is_update_host(host: &str) -> bool {
    host == "updates.discord.com" || host.ends_with(".dl2.discordapp.net")
}

/// A connection that closed without a byte from the server, early enough to blame the method.
pub fn is_drop(host: &str, received: u64, elapsed: Duration) -> bool {
    received == 0 && (is_update_host(host) || elapsed < EARLY_DROP)
}

/// Method and address index for each try. Later rounds pair each method with another address.
pub fn update_attempts(
    methods: &[Method],
    address_count: usize,
    start: usize,
) -> Vec<(Method, usize)> {
    let rounds = address_count.min(5);
    (0..rounds)
        .flat_map(|turn| {
            methods.iter().enumerate().map(move |(position, &method)| {
                let offset = (position + turn) % rounds;
                (method, (start + offset) % address_count)
            })
        })
        .collect()
}

/// The method named by a saved state file. Other versions and unknown names are ignored.
pub fn parse_saved(bytes: &[u8]) -> Option<Mode> {
    let text = match bytes {
        [0xff, 0xfe, ..] => String::from_utf16_lossy(&utf16(bytes, u16::from_le_bytes)),
        [0xfe, 0xff, ..] => String::from_utf16_lossy(&utf16(bytes, u16::from_be_bytes)),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    };
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text).trim();
    let name = text.strip_prefix(STATE_PREFIX)?;
    Mode::from_name(name).filter(|&mode| mode != Mode::Auto)
}

fn utf16(bytes: &[u8], unit: fn([u8; 2]) -> u16) -> Vec<u16> {
    let (pairs, _) = bytes.as_chunks();
    pairs.iter().map(|&pair| unit(pair)).collect()
}

pub fn format_saved(method: Mode) -> String {
    format!("{STATE_PREFIX}{}", method.name())
}

#[derive(Debug)]
struct Dead {
    methods: Vec<Method>,
    until: Duration,
}

/// What automatic mode has learned on the current network.
#[derive(Debug)]
pub struct MethodState {
    /// The global method, the only part that is saved to disk.
    pub method: Mode,
    hosts: HashMap<String, Method>,
    dead: HashMap<String, Dead>,
    addresses: HashMap<String, IpAddr>,
    fail_streak: HashMap<Mode, u32>,
    last_voice_2053: HashMap<String, Duration>,
}

impl Default for MethodState {
    fn default() -> Self {
        Self {
            method: Mode::SplitSni,
            hosts: HashMap::new(),
            dead: HashMap::new(),
            addresses: HashMap::new(),
            fail_streak: HashMap::new(),
            last_voice_2053: HashMap::new(),
        }
    }
}

impl MethodState {
    /// Forgets everything tied to the old network. The global method is kept.
    pub fn network_changed(&mut self) {
        *self = Self {
            method: self.method,
            ..Self::default()
        };
    }

    /// Cloudflare voice gateways also accept secure WebSockets on 443. A rapid
    /// retry may arrive after TLS succeeded but the voice session never started.
    /// Keep Discord's chosen host and try the alternate port only once per pair.
    pub fn voice_port(&mut self, host: &str, requested: u16, now: Duration) -> u16 {
        if requested != 2053 || !is_voice_gateway(host) {
            return requested;
        }
        self.last_voice_2053
            .retain(|_, started| now.saturating_sub(*started) < Duration::from_secs(40));
        if self.last_voice_2053.remove(host).is_some() {
            return 443;
        }
        self.last_voice_2053.insert(host.to_owned(), now);
        requested
    }

    pub fn is_dead(&mut self, host: &str, method: Method, now: Duration) -> bool {
        self.expire(host, now);
        self.dead
            .get(host)
            .is_some_and(|dead| dead.methods.contains(&method))
    }

    /// The methods to try for one connection, best first. `mode` is the configured one.
    pub fn build_order(&mut self, host: &str, mode: Mode, now: Duration) -> Vec<Method> {
        if mode != Mode::Auto {
            return vec![Method::Manual(mode)];
        }
        self.expire(host, now);
        let global = Method::Manual(self.method);
        let dead = self.dead.get_mut(host);
        let alive = |method: Method| dead.as_ref().is_none_or(|d| !d.methods.contains(&method));

        let mut order: Vec<Method> = self.hosts.get(host).copied().into_iter().collect();
        order.retain(|&method| alive(method));
        let mut add = |method: Method| {
            if alive(method) && !order.contains(&method) {
                order.push(method);
            }
        };
        // Prefer unchanged TLS for attachments unless this host already has a working method.
        if host == DISCORD_UPLOAD {
            add(Method::Plain);
        }
        // Keep preview and voice retries independent of the global browser method.
        if uses_host_route(host) {
            add(Method::Manual(Mode::SplitSni));
            add(Method::Manual(Mode::Split2));
        }
        // Google Cloud update hosts may reject urgent bytes, so try methods without OOB first.
        if host.ends_with(".dl2.discordapp.net") && self.method.name().contains("oob") {
            [
                Mode::SplitSni,
                Mode::Split2,
                Mode::TlsRec,
                Mode::TlsRecMid,
                Mode::TlsRec2,
                Mode::SplitDis,
                Mode::DisorderTls,
                Mode::RecFrag,
                Mode::Multi,
            ]
            .into_iter()
            .for_each(|mode| add(Method::Manual(mode)));
        }
        add(global);

        let update = is_update_host(host);
        let split = Method::Manual(Mode::Split2);
        if update && alive(split) && order.first() != Some(&split) {
            order.retain(|&method| method != split);
            order.insert(order.len().min(1), split);
        }
        if order.is_empty() {
            // The global method is dead here, so take the first one that is not.
            let next = strategies()
                .iter()
                .map(|&mode| Method::Manual(mode))
                .find(|&method| alive(method));
            order.push(next.unwrap_or(global));
            if next.is_none()
                && let Some(dead) = self.dead.get_mut(host)
            {
                dead.methods.clear();
            }
        }
        if update {
            let dead = self.dead.get(host);
            let mut at = order.len().min(2);
            for method in [Method::Plain, Method::Packed] {
                if !order.contains(&method) && dead.is_none_or(|d| !d.methods.contains(&method)) {
                    order.insert(at, method);
                    at += 1;
                }
            }
        }
        order
    }

    /// Where `update_attempts` should start: the address that last worked for this host.
    pub fn update_start(&self, host: &str, addresses: &[IpAddr]) -> usize {
        self.addresses
            .get(host)
            .and_then(|preferred| addresses.iter().position(|address| address == preferred))
            .unwrap_or(0)
    }

    /// Records a working connection in automatic mode. `blocked` lists the methods that failed
    /// first. Returns a new global method when the caller has to save one.
    pub fn connected(
        &mut self,
        host: &str,
        used: Method,
        blocked: &[Method],
        address: IpAddr,
    ) -> Option<Mode> {
        self.hosts.insert(host.to_owned(), used);
        if host == DISCORD_UPLOAD {
            return None;
        }
        if is_update_host(host) || uses_host_route(host) {
            self.addresses.insert(host.to_owned(), address);
            return None;
        }
        let Method::Manual(used) = used else {
            return None;
        };
        self.fail_streak.insert(used, 0);
        for &method in blocked {
            if let Method::Manual(mode) = method {
                *self.fail_streak.entry(mode).or_default() += 1;
            }
        }
        let replace = blocked.contains(&Method::Manual(self.method))
            && self.fail_streak.get(&self.method) >= Some(&2);
        replace.then(|| {
            self.method = used;
            used
        })
    }

    /// Records a request for which every attempt failed. Nothing is blamed when no method got
    /// as far as a connection, because that is an outage.
    pub fn failed(&mut self, host: &str, blocked: &[Method], now: Duration) {
        if !is_update_host(host) || blocked.is_empty() {
            return;
        }
        if self
            .hosts
            .get(host)
            .is_some_and(|learned| blocked.contains(learned))
        {
            self.hosts.remove(host);
        }
        for &method in blocked {
            self.mark_dead(host, method, now).until = now + DEAD_FOR;
        }
    }

    /// Records a connection that `is_drop` rejected. `index` is the address that was used.
    pub fn dropped(
        &mut self,
        host: &str,
        used: Method,
        addresses: &[IpAddr],
        index: usize,
        now: Duration,
    ) {
        if self.hosts.get(host) == Some(&used) {
            self.hosts.remove(host);
        }
        // A drop never extends an existing expiry.
        self.mark_dead(host, used, now);
        if is_update_host(host) || uses_host_route(host) {
            if let Some(preferred) = self.addresses.get_mut(host)
                && addresses.get(index % addresses.len().max(1)) == Some(preferred)
            {
                *preferred = addresses[(index + 1) % addresses.len()];
            }
        } else if host != DISCORD_UPLOAD
            && let Method::Manual(mode) = used
        {
            *self.fail_streak.entry(mode).or_default() += 1;
        }
    }

    fn mark_dead(&mut self, host: &str, method: Method, now: Duration) -> &mut Dead {
        let dead = self.dead.entry(host.to_owned()).or_insert_with(|| Dead {
            methods: Vec::new(),
            until: now + DEAD_FOR,
        });
        if !dead.methods.contains(&method) {
            dead.methods.push(method);
        }
        dead
    }

    fn expire(&mut self, host: &str, now: Duration) {
        if self.dead.get(host).is_some_and(|dead| dead.until <= now) {
            self.dead.remove(host);
        }
    }
}
