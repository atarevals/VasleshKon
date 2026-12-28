//! The local proxy's sockets (B-012). Decisions come from `vk_core::session`.
//! A handshake uses one blocking thread. The relay after it shares one thread with all others,
//! so an idle connection holds no thread and no buffer.

use std::collections::HashMap;
use std::io::{self, Read};
use std::net::{Ipv4Addr, SocketAddrV4, TcpListener, TcpStream};
use std::os::windows::io::AsRawSocket;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use tokio::io::AsyncWriteExt;
use tokio::net::tcp::{ReadHalf, WriteHalf};
use tokio::runtime::{Builder, Handle};
use tokio::sync::{Notify, watch};
use tokio::time::{sleep, timeout};
use vk_core::config::{Dns, Mode};
use vk_core::hello::{FlightReader, Hello, HelloReader, Step, is_handshake_reply, parse_sni, plan};
use vk_core::log::Throttle;
use vk_core::methods::{Method, MethodState, is_update_host, strategies};
use vk_core::resolver::{Answer, DnsState, Plan, RESOLVERS, is_allowed, is_voice_host};
use vk_core::services::Service;
use vk_core::session::{
    Action, Attempt, Event, Memory, Probe, Proof, Reason, Session, Tune, TuneAction, TuneEvent,
    TuneResult, test_host, tuned_recently,
};
use vk_core::status::VOICE_PORTS;
use windows_sys::Win32::Networking::WinSock::{
    LINGER, MSG_OOB, POLLRDNORM, SO_KEEPALIVE, SO_LINGER, SOL_SOCKET, WSAPOLLFD, WSAPoll, send,
    setsockopt,
};

const HELLO_TIMEOUT: Duration = Duration::from_secs(10);
const CLOSING_GRACE: Duration = Duration::from_secs(2);
/// Networks change in several steps. The reset waits until they are quiet for this long.
const NETWORK_SETTLE: Duration = Duration::from_secs(2);
const ACCEPT_RETRY: Duration = Duration::from_millis(200);
const HANDSHAKE_STACK: usize = 256 * 1024;
const RELAY_BUFFER: usize = 16 * 1024;

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// A socket that fails this often in a row, without a pause in between, is broken.
const LASTING_FAILURES: u32 = 50;
const FAILURE_PAUSE: Duration = Duration::from_secs(1);
/// A socket that Windows has invalidated reports nothing, so a quiet one is checked this often.
pub(crate) const SOCKET_CHECK: Duration = Duration::from_secs(5);

/// The parts that need a TLS client or files.
pub trait Backend: Send + Sync + 'static {
    /// Races the resolvers. `order` holds indexes into `resolver::RESOLVERS`.
    fn lookup(&self, host: &str, order: &[usize]) -> Option<(usize, Answer)>;
    /// Sends one HTTPS request to `address` with `connect` and `send_steps`.
    fn probe(&self, host: &str, address: SocketAddrV4, method: Mode) -> Probe;
    /// Writes the new global method to disk.
    fn save(&self, method: Mode);
    /// The saved method if it is new, for example written by a connection test. Cheap to call.
    fn reload(&self) -> Option<Mode>;
    /// Adds a line to the log. It starts with `[+]`, `[i]` or `[!]`.
    fn log(&self, message: &str);
}

#[derive(Clone, Debug)]
pub struct Settings {
    pub mode: Mode,
    pub services: Vec<Service>,
    pub dns: Dns,
    /// The port of the real servers.
    pub server_port: u16,
    /// The proxy listens on all of `VOICE_PORTS` too.
    pub voice_proxied: bool,
}

/// A running proxy. Dropping it closes the listener and every relay.
pub struct Proxy {
    pub(crate) shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl Proxy {
    pub fn start(
        listener: TcpListener,
        settings: Settings,
        backend: impl Backend,
    ) -> io::Result<Self> {
        let runtime = Builder::new_current_thread()
            .enable_io()
            .enable_time()
            .build()?;
        listener.set_nonblocking(true)?;
        let listener = {
            let _context = runtime.enter();
            tokio::net::TcpListener::from_std(listener)?
        };
        let mut methods = MethodState::default();
        methods.method = backend.reload().unwrap_or(methods.method);
        backend.log(&match settings.mode {
            Mode::Auto => format!(
                "[+] VasleshKon {VERSION} started · method: automatic (last: {})",
                methods.method.name()
            ),
            manual => format!(
                "[+] VasleshKon {VERSION} started · method: {} (manual)",
                manual.name()
            ),
        });
        let shared = Arc::new(Shared {
            memory: Mutex::new(Memory {
                methods,
                dns: DnsState::new(settings.dns),
            }),
            settings,
            backend: Box::new(backend),
            pending: Mutex::default(),
            last_tune: Mutex::new(None),
            throttle: Mutex::default(),
            clock: Instant::now(),
            relays: runtime.handle().clone(),
            stopping: AtomicBool::new(false),
            stop: Notify::new(),
            failure: watch::Sender::new(None),
        });

        let accepting = shared.clone();
        let thread = thread::Builder::new()
            .name("vk-relay".into())
            .spawn(move || {
                let _guard = accepting.fail_on_exit("The proxy listener stopped");
                runtime.block_on(async {
                    tokio::select! {
                        () = accepting.stop.notified() => {}
                        () = accepting.clone().accept(listener) => {}
                    }
                });
            })?;
        if shared.settings.mode == Mode::Auto {
            shared.background(|shared| shared.tune(false));
        }
        Ok(Self {
            shared,
            thread: Some(thread),
        })
    }

    /// Serves one more port. It ends with the proxy.
    pub fn listen(&self, listener: TcpListener) -> io::Result<()> {
        listener.set_nonblocking(true)?;
        let listener = {
            let _context = self.shared.relays.enter();
            tokio::net::TcpListener::from_std(listener)?
        };
        let shared = self.shared.clone();
        self.shared.relays.spawn(async move {
            let _guard = shared.fail_on_exit("A voice listener stopped");
            shared.clone().accept(listener).await;
        });
        Ok(())
    }

    /// Waits until a listener that must work has broken down. Never returns otherwise.
    pub async fn failed(&self) -> io::Error {
        let mut failure = self.shared.failure.subscribe();
        let message = match failure.wait_for(Option::is_some).await {
            Ok(message) => message.clone(),
            Err(_) => None,
        };
        io::Error::other(message.unwrap_or_default())
    }

    /// Call when an address was added or removed. Forgets what belongs to the old network.
    pub fn network_changed(&self) {
        self.shared.network_changed();
    }
}

impl Drop for Proxy {
    fn drop(&mut self) {
        self.shared.stopping.store(true, Ordering::Relaxed);
        self.shared.stop.notify_one();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

type PendingDns = HashMap<(String, u64), Arc<OnceLock<Option<Vec<Ipv4Addr>>>>>;

pub(crate) struct Shared {
    pending: Mutex<PendingDns>,
    pub(crate) settings: Settings,
    backend: Box<dyn Backend>,
    pub(crate) memory: Mutex<Memory>,
    /// Held for a whole tune, so that only one runs.
    last_tune: Mutex<Option<Duration>>,
    throttle: Mutex<Throttle>,
    clock: Instant,
    /// The runtime of the listener and all relays. It ends with the proxy.
    pub(crate) relays: Handle,
    stopping: AtomicBool,
    stop: Notify,
    /// Why the proxy no longer works. Set once.
    failure: watch::Sender<Option<String>>,
}

/// Counts failures of one socket to tell a broken one from an occasional error.
#[derive(Default)]
pub(crate) struct Trouble {
    count: u32,
    last: Option<Instant>,
}

impl Trouble {
    /// Records a failure. True once they have become permanent.
    pub(crate) fn lasts(&mut self) -> bool {
        if self.last.is_none_or(|last| last.elapsed() > FAILURE_PAUSE) {
            self.count = 0;
        }
        self.last = Some(Instant::now());
        self.count += 1;
        self.count >= LASTING_FAILURES
    }
}

/// Reports a failure if its owner ends, even by a panic, before the proxy stops.
pub(crate) struct FailOnExit(Arc<Shared>, &'static str);

impl Drop for FailOnExit {
    fn drop(&mut self) {
        if !self.0.is_stopping() {
            self.0.fail(self.1);
        }
    }
}

/// A connection that got through.
struct Relay {
    host: String,
    method: Method,
    session: Session,
    client: TcpStream,
    server: TcpStream,
    /// Bytes that arrived during the handshake and still have to be passed on.
    to_client: Vec<u8>,
    to_server: Vec<u8>,
}

/// The data stays valid after a panic: every change to it is a complete step.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Shared {
    pub(crate) fn now(&self) -> Duration {
        self.clock.elapsed()
    }

    pub(crate) fn is_stopping(&self) -> bool {
        self.stopping.load(Ordering::Relaxed)
    }

    pub(crate) fn fail_on_exit(self: &Arc<Self>, message: &'static str) -> FailOnExit {
        FailOnExit(self.clone(), message)
    }

    /// Ends `Proxy::failed`. Only the first reason counts.
    pub(crate) fn fail(&self, message: &str) {
        let first = self.failure.send_if_modified(|failure| {
            let first = failure.is_none();
            failure.get_or_insert_with(|| message.to_owned());
            first
        });
        if first {
            self.log(&format!("[!] {message}"));
        }
    }

    pub(crate) fn log(&self, message: &str) {
        self.backend.log(message);
    }

    /// Logs a message unless one with the same key appeared within the last `seconds`.
    pub(crate) fn log_once(&self, key: &str, seconds: u64, message: &str) {
        let period = Duration::from_secs(seconds);
        if lock(&self.throttle).allow(key, period, self.now()) {
            self.backend.log(message);
        }
    }

    fn save(&self, method: Mode, changed: bool) {
        self.backend.save(method);
        if changed {
            let name = method.name();
            self.log(&format!(
                "[i] Saved a working method for this network: {name}"
            ));
        }
    }

    /// Picks up a method that another program saved.
    pub(crate) fn reload(&self) {
        if self.settings.mode == Mode::Auto
            && let Some(method) = self.backend.reload()
        {
            lock(&self.memory).methods.method = method;
        }
    }

    fn network_changed(self: &Arc<Self>) {
        let network = {
            let dns = &mut lock(&self.memory).dns;
            dns.network_changed();
            dns.network()
        };
        let shared = self.clone();
        self.relays.spawn(async move {
            sleep(NETWORK_SETTLE).await;
            {
                let memory = &mut lock(&shared.memory);
                if memory.dns.network() != network {
                    return;
                }
                memory.methods.network_changed();
            }
            let message =
                "[i] Network changed (Wi-Fi, router or VPN). Checking the connection again.";
            shared.log_once("net", 10, message);
            if shared.settings.mode == Mode::Auto {
                shared.background(|shared| shared.tune(false));
            }
        });
    }

    /// Runs a blocking job on its own thread. If none can be started the job is dropped,
    /// which closes the sockets it owns.
    pub(crate) fn background(self: &Arc<Self>, job: impl FnOnce(&Arc<Self>) + Send + 'static) {
        let shared = self.clone();
        let _ = thread::Builder::new()
            .stack_size(HANDSHAKE_STACK)
            .spawn(move || job(&shared));
    }

    async fn accept(self: Arc<Self>, listener: tokio::net::TcpListener) {
        let mut trouble = Trouble::default();
        loop {
            let accepted = timeout(SOCKET_CHECK, listener.accept()).await;
            let Ok(accepted) = accepted else {
                if let Err(e) = listener.local_addr() {
                    self.fail(&format!("The proxy listener stopped: {e}"));
                    return;
                }
                continue;
            };
            match accepted.and_then(|(client, _)| client.into_std()) {
                Ok(client) => self.background(|shared| {
                    if let Some(relay) = shared.handshake(client) {
                        let relays = shared.relays.clone();
                        relays.spawn(shared.clone().relay(relay));
                    }
                }),
                Err(e) if trouble.lasts() => {
                    self.fail(&format!("The proxy listener stopped: {e}"));
                    return;
                }
                Err(e) => {
                    let message = format!("[!] Could not accept connection: {e}");
                    self.log_once("accept", 60, &message);
                    sleep(ACCEPT_RETRY).await;
                }
            }
        }
    }

    /// Everything up to the first proven bytes from the server. `None` closes the client.
    fn handshake(self: &Arc<Self>, client: TcpStream) -> Option<Relay> {
        client.set_nonblocking(false).ok()?;
        client.set_nodelay(true).ok()?;
        let (hello, to_server) = read_hello(&client)?;
        let (host, name) = parse_sni(&hello.body)?;
        if !is_allowed(&host, &self.settings.services) {
            let reason = "rejected because it is outside the selected services.";
            self.log_once(&format!("deny{host}"), 600, &format!("[i] {host} {reason}"));
            return None;
        }
        // Only a voice hostname may use the additional listeners.
        let incoming = client.local_addr().ok()?.port();
        let port = if VOICE_PORTS.contains(&incoming) {
            if !is_voice_host(&host) {
                return None;
            }
            if self.settings.mode == Mode::Auto {
                lock(&self.memory)
                    .methods
                    .voice_port(&host, incoming, self.now())
            } else {
                incoming
            }
        } else {
            self.settings.server_port
        };
        if incoming == 2053 && port == 443 {
            self.log_once(
                &format!("voice443{host}"),
                10,
                &format!("[i] Retrying {host} on HTTPS port 443."),
            );
        }
        let service = service_name(&host);
        let update = is_update_host(&host);
        let started = self.now();
        let elapsed = || (self.now() - started).as_millis();
        let Some(addresses) = self.resolve(&host).filter(|ips| !ips.is_empty()) else {
            let reason = "DNS lookup failed. Check your internet connection.";
            let message = format!("[!] {service}: {host} {reason}");
            self.log_once(&format!("res{host}"), 60, &message);
            return None;
        };
        if update {
            let (size, count) = (hello.body.len(), addresses.len());
            let message =
                format!("[i] {host} · TLS ClientHello {size} bytes · DNS addresses {count}");
            self.log_once(&format!("hello{host}{size}"), 15, &message);
        }
        self.reload();
        let mode = self.settings.mode;
        let mut session = {
            let memory = &mut lock(&self.memory);
            Session::new(&host, mode, addresses, memory, started, self.now())
        };

        let mut proven = None;
        let mut event = Event::Start;
        loop {
            let action = session.next(event, &mut lock(&self.memory), self.now());
            event = match action {
                Action::Try(_) if self.is_stopping() => return None,
                Action::Try(attempt) => {
                    let steps = plan(attempt.method, hello.header, &hello.body, name.clone())?;
                    match self.attempt(&host, port, &attempt, &steps, &client) {
                        Ok((server, reply)) => {
                            proven = Some((server, reply, attempt.method));
                            Event::Connected
                        }
                        Err(event) => event,
                    }
                }
                Action::Refresh => Event::Refreshed(self.lookup(&host).1),
                Action::Tune => {
                    self.tune(true);
                    Event::Tuned
                }
                Action::Relay { save } => {
                    if let Some(method) = save {
                        self.save(method, true);
                    }
                    let (server, to_client, method) = proven?;
                    if update {
                        let (address, count, attempts) = session.progress();
                        let message =
                            format!("[i] {host} · address {address}/{count} · attempt {attempts}");
                        self.log_once(&format!("winner{host}"), 10, &message);
                    }
                    let (method_name, ms) = (method.name(), elapsed());
                    let message =
                        format!("[+] {service}: {host} connected · {method_name} · setup {ms} ms");
                    self.log_once(&format!("connected{host}{method_name}"), 10, &message);
                    keep_alive(&client).ok()?;
                    keep_alive(&server).ok()?;
                    return Some(Relay {
                        host,
                        method,
                        session,
                        client,
                        server,
                        to_client,
                        to_server,
                    });
                }
                Action::Close(reason) => {
                    let (key, seconds, message) = match reason {
                        Reason::ClientGone => {
                            let ms = elapsed();
                            let message = format!("[i] {host} · client stopped waiting · {ms} ms");
                            ("gone", 10, message)
                        }
                        Reason::Unreachable => {
                            let reason = "is unreachable. You may be offline.";
                            ("down", 30, format!("[!] {service}: {host} {reason}"))
                        }
                        Reason::Failed { attempts } => {
                            let reason = format!("client connection failed ({attempts} attempts).");
                            ("blk", 30, format!("[!] {service}: {host} {reason}"))
                        }
                    };
                    self.log_once(&format!("{key}{host}"), seconds, &message);
                    return None;
                }
            };
            if event != Event::Connected && is_gone(&client) {
                event = Event::ClientGone;
            }
        }
    }

    /// One method on one address. On success returns the server's first bytes.
    fn attempt(
        &self,
        host: &str,
        port: u16,
        attempt: &Attempt,
        steps: &[Step],
        client: &TcpStream,
    ) -> Result<(TcpStream, Vec<u8>), Event> {
        let address = SocketAddrV4::new(attempt.address, port);
        let server = connect(address, attempt.connect_timeout).ok_or(Event::NoConnect)?;
        let sent = server
            .set_write_timeout(Some(attempt.reply_timeout))
            .and_then(|()| send_steps(&server, steps));
        let phase = if sent.is_err() {
            "sending"
        } else {
            "server response"
        };
        match sent.and_then(|()| read_proof(&server, client, attempt)) {
            Ok(proof) => Ok((server, proof)),
            Err(e) => {
                if attempt.proof == Proof::Flight && !is_gone(client) {
                    let method = attempt.method.name();
                    let message =
                        format!("[!] {host} TLS attempt failed ({method}) · {phase} · {e}");
                    self.log_once(&format!("flight{host}{method}"), 30, &message);
                }
                Err(Event::Blocked)
            }
        }
    }

    /// Cached addresses if there are any, otherwise a lookup.
    pub(crate) fn resolve(self: &Arc<Self>, host: &str) -> Option<Vec<Ipv4Addr>> {
        // Register cache misses before releasing the lock. A burst of thumbnails
        // should only start one resolver race per host on this network.
        let mut pending = lock(&self.pending);
        let (plan, network) = {
            let dns = &mut lock(&self.memory).dns;
            (dns.plan(host, self.now()), dns.network())
        };
        match plan {
            Plan::Use(ips) => Some(ips),
            Plan::UseAndRefresh(ips) => {
                let host = host.to_owned();
                self.background(move |shared| {
                    shared.lookup(&host);
                });
                Some(ips)
            }
            Plan::Query => {
                let key = (host.to_owned(), network);
                let result = pending.entry(key.clone()).or_default().clone();
                drop(pending);
                result
                    .get_or_init(|| {
                        let answer = self.lookup(host).0;
                        lock(&self.pending).remove(&key);
                        answer
                    })
                    .clone()
            }
        }
    }

    /// The addresses to use for a new connection, and the same without the built-in fallback.
    fn lookup(&self, host: &str) -> (Option<Vec<Ipv4Addr>>, Option<Vec<Ipv4Addr>>) {
        let query = || {
            let (order, network) = {
                let dns = &lock(&self.memory).dns;
                (dns.resolver_order(), dns.network())
            };
            let reply = self.backend.lookup(host, &order);
            (order, network, reply)
        };
        let (mut order, mut network, mut reply) = query();
        // Keep a pending connection alive across a network switch. Retry at most once.
        if network != lock(&self.memory).dns.network() && !self.is_stopping() {
            (order, network, reply) = query();
        }
        // The last winner goes first, so another one is news.
        if let Some((winner, _)) = reply
            && order.first() != Some(&winner)
        {
            let name = RESOLVERS[winner].name;
            let preferred = matches!(self.settings.dns, Dns::Auto | Dns::Cloudflare);
            let note = if preferred && RESOLVERS[winner].family != Dns::Cloudflare {
                " (Cloudflare did not respond on this network)"
            } else {
                ""
            };
            let message = format!("[i] DNS server: {name}{note}");
            self.log_once(&format!("dns{winner}"), 600, &message);
        }
        let silent = reply.is_none();
        let (ips, answered) = {
            let dns = &mut lock(&self.memory).dns;
            let answered = !silent && network == dns.network();
            (dns.finish(host, reply, network, self.now()), answered)
        };
        if silent && ips.is_some() {
            let message = "[!] No DNS server responded. Using known Discord addresses.";
            self.log_once("dnsfallback", 120, message);
        }
        let fresh = ips.clone().filter(|_| answered);
        (ips, fresh)
    }

    fn tune(self: &Arc<Self>, force: bool) {
        let asked = self.now();
        let mut last = lock(&self.last_tune);
        if tuned_recently(*last, force, asked, self.now()) {
            return;
        }
        let host = test_host(&self.settings.services);
        let Some(ips) = self.resolve(host).filter(|ips| !ips.is_empty()) else {
            let message = format!("[!] {host} could not be resolved. Are you online?");
            self.log_once("tunedns", 60, &message);
            return;
        };
        let target = |address| SocketAddrV4::new(address, self.settings.server_port);
        let (current, mut tune) = {
            let methods = &lock(&self.memory).methods;
            (methods.method, Tune::new(force, ips, methods))
        };
        let mut works = false;
        let mut compared = false;
        let mut event = TuneEvent::Start;
        let result = loop {
            if self.is_stopping() {
                return;
            }
            let action = tune.next(event, &mut lock(&self.memory).methods);
            event = match action {
                TuneAction::Probe { address, method } => {
                    let result = self.backend.probe(host, target(address), method);
                    works = matches!(result, Probe::Passed(_));
                    TuneEvent::Probed(result)
                }
                TuneAction::ProbeAll { address } => {
                    if !compared {
                        compared = true;
                        self.log(&if works {
                            "[i] Checking for faster alternatives to the current method.".into()
                        } else {
                            let name = current.name();
                            format!("[i] {name} failed on this network. Trying all methods...")
                        });
                    }
                    TuneEvent::ProbedAll(self.probe_all(host, target(address)))
                }
                TuneAction::Done(result) => break result,
            };
        };
        let ready = |method: Mode, ms| {
            let name = method.name();
            self.log(&format!("[+] Connection ready · method: {name} · {ms} ms"));
        };
        match result {
            TuneResult::Save { method, ms } => {
                self.save(method, method != current);
                ready(method, ms);
            }
            TuneResult::Keep { ms } => ready(current, ms),
            TuneResult::Offline => {
                let message = "[!] Offline. VasleshKon will resume when the connection returns.";
                self.log_once("tunenet", 60, message);
                return;
            }
            TuneResult::NoneWorked => {
                let message = "[!] No method worked. Run a connection test and share the report \
                               with us.";
                self.log_once("tunefail", 60, message);
            }
        }
        *last = Some(self.now());
    }

    fn probe_all(&self, host: &str, address: SocketAddrV4) -> Vec<(Mode, u32)> {
        thread::scope(|scope| {
            let probes: Vec<_> = strategies()
                .iter()
                .map(|&method| {
                    let probe = move || self.backend.probe(host, address, method);
                    (method, thread::Builder::new().spawn_scoped(scope, probe))
                })
                .collect();
            probes
                .into_iter()
                .filter_map(|(method, probe)| match probe.ok()?.join() {
                    Ok(Probe::Passed(ms)) => Some((method, ms)),
                    _ => None,
                })
                .collect()
        })
    }

    async fn relay(self: Arc<Self>, relay: Relay) {
        let (host, session) = (relay.host, relay.session);
        let sockets = [relay.client, relay.server].map(|socket| {
            socket.set_nonblocking(true)?;
            tokio::net::TcpStream::from_std(socket)
        });
        let [Ok(mut client), Ok(mut server)] = sockets else {
            return;
        };
        if client.write_all(&relay.to_client).await.is_err() {
            return;
        }
        drop(relay.to_client);

        let (sent, received) = (AtomicU64::new(0), AtomicU64::new(0));
        {
            let (client_read, client_write) = client.split();
            let (server_read, server_write) = server.split();
            let up = pump(client_read, server_write, relay.to_server, &sent);
            let down = pump(server_read, client_write, Vec::new(), &received);
            tokio::pin!(up, down);
            // An error in either direction ends both. A clean end of the client's side leaves
            // the server free to finish, but not the other way round.
            tokio::select! {
                result = &mut up => if result.is_ok() {
                    let _ = down.await;
                },
                result = &mut down => if result.is_ok() {
                    let _ = timeout(CLOSING_GRACE, up).await;
                },
            }
        }
        drop((client, server));
        let received = received.into_inner();
        let dropped = session.closed(received, &mut lock(&self.memory), self.now());
        if dropped {
            let (service, method) = (service_name(&host), relay.method.name());
            let message = format!(
                "[!] {service}: {host} dropped after connecting ({method}). Trying the next method."
            );
            self.log_once(&format!("rst{host}{method}"), 30, &message);
        }
    }
}

fn service_name(host: &str) -> &'static str {
    let mut services = Service::ALL.into_iter();
    services
        .find(|&service| is_allowed(host, &[service]))
        .map_or("?", Service::name)
}

/// Copies until the end of `from`, then ends `to`. Holds a buffer only while data is moving.
async fn pump(
    from: ReadHalf<'_>,
    mut to: WriteHalf<'_>,
    early: Vec<u8>,
    copied: &AtomicU64,
) -> io::Result<()> {
    to.write_all(&early).await?;
    drop(early);
    loop {
        from.readable().await?;
        let mut buffer = vec![0; RELAY_BUFFER];
        loop {
            match from.try_read(&mut buffer) {
                Ok(0) => return to.shutdown().await,
                Ok(count) => {
                    to.write_all(&buffer[..count]).await?;
                    copied.fetch_add(count as u64, Ordering::Relaxed);
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) => return Err(e),
            }
        }
    }
}

/// The ClientHello and any bytes the client sent after it.
fn read_hello(mut client: &TcpStream) -> Option<(Hello, Vec<u8>)> {
    client.set_read_timeout(Some(HELLO_TIMEOUT)).ok()?;
    let mut reader = HelloReader::default();
    let mut buffer = [0; 4096];
    loop {
        let count = client.read(&mut buffer).ok().filter(|&count| count > 0)?;
        if let Some((hello, used)) = reader.push(&buffer[..count]).ok()? {
            return Some((hello, buffer[used..count].to_vec()));
        }
    }
}

/// A connected socket that sends each write as its own segment. `None` if unreachable.
pub fn connect(address: SocketAddrV4, timeout: Duration) -> Option<TcpStream> {
    let server = TcpStream::connect_timeout(&address.into(), timeout).ok()?;
    server.set_nodelay(true).ok()?;
    Some(server)
}

/// Puts the TTL back when dropped, so no failure can leave it at 1.
struct LowTtl<'a> {
    socket: &'a TcpStream,
    earlier: u32,
}

impl Drop for LowTtl<'_> {
    fn drop(&mut self) {
        let _ = self.socket.set_ttl(self.earlier);
    }
}

/// Sends a planned ClientHello. The socket must have Nagle's algorithm off.
pub fn send_steps(mut socket: &TcpStream, steps: &[Step]) -> io::Result<()> {
    let mut low = None;
    for step in steps {
        match step {
            Step::Send(bytes) => io::Write::write_all(&mut socket, bytes)?,
            Step::SendUrgent(bytes) => send_urgent(socket, bytes)?,
            Step::LowTtl => {
                let earlier = socket.ttl()?;
                low = Some(LowTtl { socket, earlier });
                socket.set_ttl(1)?;
            }
            Step::RestoreTtl => low = None,
            Step::Wait(time) => thread::sleep(*time),
        }
    }
    drop(low);
    Ok(())
}

/// One call, because only the last byte of a call is urgent.
fn send_urgent(socket: &TcpStream, bytes: &[u8]) -> io::Result<()> {
    let length = i32::try_from(bytes.len()).map_err(io::Error::other)?;
    // SAFETY: the socket is open and the pointer and length describe `bytes`.
    let sent = unsafe { send(raw(socket), bytes.as_ptr(), length, MSG_OOB) };
    match sent {
        _ if sent == length => Ok(()),
        0.. => Err(io::ErrorKind::WriteZero.into()),
        _ => Err(io::Error::last_os_error()),
    }
}

/// Reads until the attempt is proven. Everything read is returned.
fn read_proof(
    mut server: &TcpStream,
    client: &TcpStream,
    attempt: &Attempt,
) -> io::Result<Vec<u8>> {
    let deadline = Instant::now() + attempt.reply_timeout;
    let mut flight = FlightReader::default();
    let mut buffer = [0; 4096];
    loop {
        wait_readable(server, client, deadline)?;
        let count = server.read(&mut buffer)?;
        let bytes = &buffer[..count];
        if bytes.is_empty() {
            let message = "incomplete TLS response";
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, message));
        }
        match attempt.proof {
            Proof::FirstBytes if is_handshake_reply(bytes) => return Ok(bytes.to_vec()),
            Proof::FirstBytes => return Err(io::ErrorKind::InvalidData.into()),
            Proof::Flight => match flight.push(bytes) {
                Ok(Some((mut proof, used))) => {
                    proof.extend_from_slice(&bytes[used..]);
                    return Ok(proof);
                }
                Ok(None) => {}
                Err(rejected) => {
                    return Err(io::Error::new(io::ErrorKind::InvalidData, rejected.0));
                }
            },
        }
    }
}

/// Waits for data or an end on `server`. Fails at the deadline or when the client leaves.
fn wait_readable(server: &TcpStream, client: &TcpStream, deadline: Instant) -> io::Result<()> {
    let left = deadline.saturating_duration_since(Instant::now());
    let [server, client] = poll([(server, POLLRDNORM), (client, 0)], left)?;
    if server != 0 {
        Ok(())
    } else if client != 0 {
        Err(io::ErrorKind::ConnectionAborted.into())
    } else {
        let message = "TLS response timed out";
        Err(io::Error::new(io::ErrorKind::TimedOut, message))
    }
}

/// Whether the client closed its connection.
fn is_gone(client: &TcpStream) -> bool {
    !matches!(poll([(client, 0)], Duration::ZERO), Ok([0]))
}

/// Waits for the wanted events. A hang-up or an error is always reported.
fn poll<const N: usize>(
    sockets: [(&TcpStream, i16); N],
    timeout: Duration,
) -> io::Result<[i16; N]> {
    let mut entries = sockets.map(|(socket, events)| WSAPOLLFD {
        fd: raw(socket),
        events,
        revents: 0,
    });
    let milliseconds = i32::try_from(timeout.as_millis()).unwrap_or(i32::MAX);
    // SAFETY: the pointer and length describe `entries`, whose sockets are open.
    if unsafe { WSAPoll(entries.as_mut_ptr(), N as u32, milliseconds) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(entries.map(|entry| entry.revents))
}

fn keep_alive(socket: &TcpStream) -> io::Result<()> {
    let on = 1i32.to_ne_bytes();
    // SAFETY: the socket is open and the option value is a 4-byte integer.
    let result = unsafe { setsockopt(raw(socket), SOL_SOCKET, SO_KEEPALIVE, on.as_ptr(), 4) };
    match result {
        0 => Ok(()),
        _ => Err(io::Error::last_os_error()),
    }
}

/// Makes the next close a reset, so that a cut response cannot pass for a whole one.
pub(crate) fn reset_on_close(socket: &TcpStream) -> io::Result<()> {
    let linger = LINGER {
        l_onoff: 1,
        l_linger: 0,
    };
    let size = size_of::<LINGER>() as i32;
    // SAFETY: the socket is open and the pointer and size describe `linger`.
    let result = unsafe {
        setsockopt(
            raw(socket),
            SOL_SOCKET,
            SO_LINGER,
            (&raw const linger).cast(),
            size,
        )
    };
    match result {
        0 => Ok(()),
        _ => Err(io::Error::last_os_error()),
    }
}

fn raw(socket: &TcpStream) -> usize {
    socket.as_raw_socket() as usize
}
