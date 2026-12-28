//! The attempt loop of one connection and the search for a new global method (B-012, B-013).
//! Both are state machines: the caller does the work, reports what happened and gets the next
//! action. `now` is any monotonic time.

use std::net::{IpAddr, Ipv4Addr};
use std::time::Duration;

use crate::config::Mode;
use crate::methods::{
    Method, MethodState, is_drop, is_update_host, is_voice_gateway, pick_best, prefer_measured,
    should_recheck, strategies, update_attempts, uses_host_route,
};
use crate::resolver::DnsState;
use crate::services::{DISCORD_UPLOAD, Service};

const UPDATE_ATTEMPTS: u32 = 64;
const UPDATE_LIMIT: Duration = Duration::from_secs(11);
const SEARCH_LIMIT: Duration = Duration::from_secs(20);
const TUNE_INTERVAL: Duration = Duration::from_secs(20);

/// What all connections share.
#[derive(Debug)]
pub struct Memory {
    pub methods: MethodState,
    pub dns: DnsState,
}

/// What proves that a method got through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Proof {
    /// `is_handshake_reply` accepts the first bytes.
    FirstBytes,
    /// `FlightReader` completes.
    Flight,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Attempt {
    pub address: Ipv4Addr,
    pub method: Method,
    pub connect_timeout: Duration,
    pub proof: Proof,
    /// For the whole proof, counted from the end of the ClientHello.
    pub reply_timeout: Duration,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Event {
    Start,
    Connected,
    /// No TCP connection, timeout included.
    NoConnect,
    /// A TCP connection without the proof, timeout included.
    Blocked,
    /// The addresses from `Action::Refresh`. `None` if no resolver answered.
    Refreshed(Option<Vec<Ipv4Addr>>),
    Tuned,
    ClientGone,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Try(Attempt),
    /// Query the resolvers again, past the cache.
    Refresh,
    /// Run a forced `Tune`, or wait for the one in progress.
    Tune,
    /// Forward the proof to the client and relay. `save` is a new global method for the file.
    Relay {
        save: Option<Mode>,
    },
    Close(Reason),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    ClientGone,
    /// No attempt got a TCP connection, which looks like an outage.
    Unreachable,
    Failed {
        attempts: u32,
    },
}

#[derive(Debug)]
pub struct Session {
    host: String,
    automatic: bool,
    /// An update host in automatic mode, which varies the address along with the method.
    update: bool,
    started: Duration,
    addresses: Vec<Ipv4Addr>,
    address: usize,
    order: Vec<Method>,
    /// The position in `order`, or in `plan` for an update host.
    position: usize,
    plan: Vec<(Method, usize)>,
    method: Method,
    attempts: u32,
    no_connect: usize,
    blocked: Vec<Method>,
    refreshed: bool,
    tuned: bool,
}

impl Session {
    /// `started` is when the ClientHello was complete, before the lookup.
    /// `addresses` must not be empty.
    pub fn new(
        host: &str,
        mode: Mode,
        addresses: Vec<Ipv4Addr>,
        memory: &mut Memory,
        started: Duration,
        now: Duration,
    ) -> Self {
        let methods = &mut memory.methods;
        let automatic = mode == Mode::Auto;
        let update = automatic && is_update_host(host);
        let mut order = methods.build_order(host, mode, now);
        let mut plan = Vec::new();
        if update {
            for &mode in strategies() {
                let method = Method::Manual(mode);
                if !order.contains(&method) && !methods.is_dead(host, method, now) {
                    order.push(method);
                }
            }
            let start = methods.update_start(host, &ip_addresses(&addresses));
            plan = update_attempts(&order, addresses.len(), start);
        }
        let address = if automatic && uses_host_route(host) {
            methods.update_start(host, &ip_addresses(&addresses))
        } else {
            0
        };
        Self {
            host: host.to_owned(),
            automatic,
            update,
            started,
            addresses,
            address,
            method: order[0],
            order,
            position: 0,
            plan,
            attempts: 0,
            no_connect: 0,
            blocked: Vec::new(),
            refreshed: false,
            tuned: false,
        }
    }

    pub fn next(&mut self, event: Event, memory: &mut Memory, now: Duration) -> Action {
        match event {
            Event::Start => {}
            Event::ClientGone => return Action::Close(Reason::ClientGone),
            Event::Connected => return self.connected(memory),
            Event::NoConnect => {
                self.no_connect += 1;
                if !self.update {
                    self.address += 1;
                }
                let limit = if self.update { 5 } else { 3 };
                if self.no_connect >= self.addresses.len().min(limit) {
                    if self.refreshed {
                        return self.give_up(memory, now);
                    }
                    self.refreshed = true;
                    return Action::Refresh;
                }
            }
            Event::Blocked => {
                self.no_connect = 0;
                self.blocked.push(self.method);
                if !self.update {
                    self.address += 1;
                    self.position += 1;
                }
            }
            Event::Refreshed(fresh) => {
                let fresh = fresh.filter(|ips| !ips.is_empty() && *ips != self.addresses);
                let Some(fresh) = fresh else {
                    return self.give_up(memory, now);
                };
                self.addresses = fresh;
                self.address = 0;
                self.no_connect = 0;
                if self.update {
                    self.plan = update_attempts(&self.order, self.addresses.len(), 0);
                    self.position = 0;
                }
            }
            Event::Tuned => {
                let global = Method::Manual(memory.methods.method);
                if !self.order.contains(&global) && !memory.methods.is_dead(&self.host, global, now)
                {
                    self.order.push(global);
                }
            }
        }
        self.attempt(memory, now)
    }

    fn attempt(&mut self, memory: &mut Memory, now: Duration) -> Action {
        let elapsed = now.saturating_sub(self.started);
        if self.update {
            let Some(&(method, address)) = self.plan.get(self.position) else {
                return self.give_up(memory, now);
            };
            if self.attempts >= UPDATE_ATTEMPTS || elapsed >= UPDATE_LIMIT {
                return self.give_up(memory, now);
            }
            self.position += 1;
            self.method = method;
            self.address = address;
        } else {
            if self.position == self.order.len() {
                if !self.automatic {
                    return self.give_up(memory, now);
                }
                if !self.tuned && self.host != DISCORD_UPLOAD && !uses_host_route(&self.host) {
                    self.tuned = true;
                    return Action::Tune;
                }
                let next = strategies()
                    .iter()
                    .map(|&mode| Method::Manual(mode))
                    .find(|&method| {
                        !self.order.contains(&method)
                            && !memory.methods.is_dead(&self.host, method, now)
                    });
                match next {
                    Some(method) if elapsed <= SEARCH_LIMIT => self.order.push(method),
                    _ => return self.give_up(memory, now),
                }
            }
            self.method = self.order[self.position];
        }
        self.attempts += 1;

        let (connect, proof, reply) = if self.update {
            (1500, Proof::Flight, 2200)
        } else if self.automatic && is_voice_gateway(&self.host) {
            (1200, Proof::Flight, 1800)
        } else if self.automatic && uses_host_route(&self.host) {
            (1500, Proof::Flight, 2500)
        } else if is_update_host(&self.host) {
            (3000, Proof::Flight, 6000)
        } else {
            (3000, Proof::FirstBytes, 3000)
        };
        Action::Try(Attempt {
            address: self.current_address(),
            method: self.method,
            connect_timeout: Duration::from_millis(connect),
            proof,
            reply_timeout: Duration::from_millis(reply),
        })
    }

    fn current_address(&self) -> Ipv4Addr {
        self.addresses[self.address % self.addresses.len()]
    }

    fn connected(&mut self, memory: &mut Memory) -> Action {
        let address = self.current_address().into();
        let save = if self.automatic {
            let methods = &mut memory.methods;
            methods.connected(&self.host, self.method, &self.blocked, address)
        } else {
            None
        };
        Action::Relay { save }
    }

    fn give_up(&mut self, memory: &mut Memory, now: Duration) -> Action {
        if self.update || self.no_connect > 0 {
            memory.dns.forget(&self.host, &self.addresses);
        }
        if self.update {
            memory.methods.failed(&self.host, &self.blocked, now);
        }
        Action::Close(if self.blocked.is_empty() {
            Reason::Unreachable
        } else {
            Reason::Failed {
                attempts: self.attempts,
            }
        })
    }

    /// Position and number of the addresses, and the attempts so far, for the log.
    pub fn progress(&self) -> (usize, usize, u32) {
        let count = self.addresses.len();
        (self.address % count + 1, count, self.attempts)
    }

    /// Reports the end of the relay. `received` counts server bytes after the proof.
    /// True when the method is blamed for a connection that died at once.
    pub fn closed(&self, received: u64, memory: &mut Memory, now: Duration) -> bool {
        let elapsed = now.saturating_sub(self.started);
        let dropped = self.automatic && is_drop(&self.host, received, elapsed);
        if dropped {
            let addresses = ip_addresses(&self.addresses);
            let methods = &mut memory.methods;
            methods.dropped(&self.host, self.method, &addresses, self.address, now);
        }
        dropped
    }
}

/// The attempts of the update bridge, which brings its own TLS client. In contrast to
/// `Session`, a manual method only goes first, and failures are not remembered.
pub fn bridge_plan(
    host: &str,
    mode: Mode,
    addresses: &[Ipv4Addr],
    methods: &mut MethodState,
    now: Duration,
) -> Vec<(Method, Ipv4Addr)> {
    let mut order = methods.build_order(host, mode, now);
    let manual = strategies().iter().map(|&mode| Method::Manual(mode));
    for method in manual.filter(|&method| !methods.is_dead(host, method, now)) {
        if !order.contains(&method) {
            order.push(method);
        }
    }
    if !order.contains(&Method::Plain) {
        order.push(Method::Plain);
    }
    let start = methods.update_start(host, &ip_addresses(addresses));
    update_attempts(&order, addresses.len(), start)
        .into_iter()
        .map(|(method, address)| (method, addresses[address]))
        .collect()
}

/// Remembers what worked for the bridge. `Plain` and `Packed` are never learned here.
pub fn bridge_connected(
    host: &str,
    mode: Mode,
    method: Method,
    address: Ipv4Addr,
    methods: &mut MethodState,
) {
    if mode == Mode::Auto && matches!(method, Method::Manual(_)) {
        methods.connected(host, method, &[], address.into());
    }
}

fn ip_addresses(addresses: &[Ipv4Addr]) -> Vec<IpAddr> {
    addresses.iter().copied().map(IpAddr::V4).collect()
}

/// The host that stands for the whole network when methods are compared.
pub fn test_host(services: &[Service]) -> &'static str {
    if services.contains(&Service::Discord) {
        "discord.com"
    } else if services.contains(&Service::Roblox) {
        "www.roblox.com"
    } else if services.contains(&Service::Wattpad) {
        "www.wattpad.com"
    } else {
        services.first().map_or("discord.com", |s| s.domains()[0])
    }
}

/// Whether a tune can be skipped. `asked` is when the caller wanted one and `now` is after
/// waiting for its turn. `last` is the end of the last tune that reached the network.
pub fn tuned_recently(last: Option<Duration>, force: bool, asked: Duration, now: Duration) -> bool {
    last.is_some_and(|last| last > asked || (force && now.saturating_sub(last) < TUNE_INTERVAL))
}

/// One HTTPS request through a method.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Probe {
    /// Milliseconds from the start of the connection to the first byte of the response.
    Passed(u32),
    Blocked,
    NoConnect,
}

#[derive(Debug, PartialEq, Eq)]
pub enum TuneEvent {
    Start,
    Probed(Probe),
    /// The methods that passed, in any order.
    ProbedAll(Vec<(Mode, u32)>),
}

#[derive(Debug, PartialEq, Eq)]
pub enum TuneAction {
    Probe {
        address: Ipv4Addr,
        method: Mode,
    },
    /// Probe every method at the same time.
    ProbeAll {
        address: Ipv4Addr,
    },
    Done(TuneResult),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TuneResult {
    /// The method works and has to be written to the file.
    Save {
        method: Mode,
        ms: u32,
    },
    /// The current slow method works and nothing is clearly faster.
    Keep {
        ms: u32,
    },
    /// Nothing was learned, so the next tune does not have to wait.
    Offline,
    NoneWorked,
}

/// Checks the global method and looks for a better one if needed.
#[derive(Debug)]
pub struct Tune {
    addresses: Vec<Ipv4Addr>,
    current: Mode,
    /// Set when the current method works but is slow enough to be compared.
    current_ms: Option<u32>,
    force: bool,
    stage: Stage,
    passed: Vec<(Mode, u32)>,
}

#[derive(Clone, Copy, Debug)]
enum Stage {
    /// Checking the current method, on the first or second try.
    Current(usize),
    /// Comparing all methods at this address index.
    Compare(usize),
}

impl Tune {
    /// `addresses` must not be empty. A forced tune does not try the current method first.
    pub fn new(force: bool, addresses: Vec<Ipv4Addr>, methods: &MethodState) -> Self {
        Self {
            addresses,
            current: methods.method,
            current_ms: None,
            force,
            stage: Stage::Current(0),
            passed: Vec::new(),
        }
    }

    pub fn next(&mut self, event: TuneEvent, methods: &mut MethodState) -> TuneAction {
        match (self.stage, event) {
            (_, TuneEvent::Start) if self.force => self.compare(0),
            (_, TuneEvent::Start) => self.probe(self.current),
            (Stage::Current(_), TuneEvent::Probed(Probe::Passed(ms))) => {
                if should_recheck(self.current) {
                    self.current_ms = Some(ms);
                    return self.compare(0);
                }
                self.save(self.current, ms, methods)
            }
            (Stage::Current(0), TuneEvent::Probed(Probe::NoConnect)) => {
                self.stage = Stage::Current(1);
                self.probe(self.current)
            }
            (Stage::Current(_), TuneEvent::Probed(Probe::NoConnect)) => {
                TuneAction::Done(TuneResult::Offline)
            }
            (Stage::Current(_), _) => self.compare(0),
            (Stage::Compare(_), TuneEvent::ProbedAll(passed)) => {
                self.passed = passed;
                self.confirm()
            }
            (Stage::Compare(_), TuneEvent::Probed(result)) => {
                let Some(best) = self.best() else {
                    return self.none_confirmed();
                };
                if !matches!(result, Probe::Passed(_)) {
                    self.passed.retain(|&(method, _)| method != best);
                    return self.confirm();
                }
                let ms = self.passed.iter().find(|&&(method, _)| method == best);
                let ms = ms.map_or(0, |&(_, ms)| ms);
                match self.current_ms {
                    Some(current_ms) if !prefer_measured(best, ms, self.current, current_ms) => {
                        TuneAction::Done(TuneResult::Keep { ms: current_ms })
                    }
                    _ => self.save(best, ms, methods),
                }
            }
        }
    }

    fn best(&self) -> Option<Mode> {
        pick_best(&self.passed, |_| true)
    }

    fn compare(&mut self, address: usize) -> TuneAction {
        self.stage = Stage::Compare(address);
        TuneAction::ProbeAll {
            address: self.addresses[address],
        }
    }

    /// The winner has to pass a second probe.
    fn confirm(&mut self) -> TuneAction {
        match self.best() {
            Some(best) => self.probe(best),
            None => self.none_confirmed(),
        }
    }

    fn none_confirmed(&mut self) -> TuneAction {
        if let Some(ms) = self.current_ms {
            return TuneAction::Done(TuneResult::Keep { ms });
        }
        match self.stage {
            Stage::Compare(0) if self.addresses.len() > 1 => self.compare(1),
            _ => TuneAction::Done(TuneResult::NoneWorked),
        }
    }

    fn probe(&self, method: Mode) -> TuneAction {
        let (Stage::Current(address) | Stage::Compare(address)) = self.stage;
        TuneAction::Probe {
            address: self.addresses[address % self.addresses.len()],
            method,
        }
    }

    fn save(&self, method: Mode, ms: u32, methods: &mut MethodState) -> TuneAction {
        methods.method = method;
        TuneAction::Done(TuneResult::Save { method, ms })
    }
}
