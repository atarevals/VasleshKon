//! Drives the local DNS listener on loopback. Public addresses only appear in answers. Nothing
//! connects to them.
#![cfg(windows)]

use std::collections::HashMap;
use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpListener, TcpStream, UdpSocket};
use std::os::windows::io::AsRawSocket;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use tokio::time::timeout;
use vk_core::config::{Dns, Mode, ServiceConfig};
use vk_core::resolver::{Answer, build_query, parse_answer};
use vk_core::services::Service;
use vk_core::session::Probe;
use vk_windows::backend::{Engine, Network};
use vk_windows::dns;
use vk_windows::tls::TlsClient;
use vk_windows::transport::{Backend, Proxy, Settings};
use windows_sys::Win32::Networking::WinSock::closesocket;

const VOICE: &str = "rotterdam1.discord.media";
const VOICE_IP: Ipv4Addr = Ipv4Addr::new(66, 22, 1, 1);
const ANY: SocketAddrV4 = SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0);

#[derive(Default)]
struct State {
    /// What each voice host resolves to. A missing host gets no answer from any resolver.
    answers: HashMap<String, Vec<Ipv4Addr>>,
    /// Lookups wait while this is set.
    held: bool,
    running: usize,
    log: Vec<String>,
}

#[derive(Clone, Default)]
struct Fake(Arc<(Mutex<State>, Condvar)>);

impl Fake {
    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.0.0.lock().unwrap()
    }

    fn hold(&self, held: bool) {
        self.state().held = held;
        self.0.1.notify_all();
    }
}

impl Backend for Fake {
    fn lookup(&self, host: &str, order: &[usize]) -> Option<(usize, Answer)> {
        let mut state = self.state();
        state.running += 1;
        while state.held {
            state = self.0.1.wait(state).unwrap();
        }
        state.running -= 1;
        let ips = state.answers.get(host)?.clone();
        Some((order[0], Answer { ips, ttl: 300 }))
    }

    fn probe(&self, _: &str, _: SocketAddrV4, _: Mode) -> Probe {
        Probe::NoConnect
    }

    fn save(&self, _: Mode) {}

    fn reload(&self) -> Option<Mode> {
        None
    }

    fn log(&self, message: &str) {
        self.state().log.push(message.into());
    }
}

struct Setup {
    proxy: Proxy,
    proxy_address: SocketAddr,
    dns: SocketAddr,
    fake: Fake,
    /// The raw listening sockets, TCP then UDP.
    raw: [u64; 2],
}

impl Setup {
    fn new() -> Self {
        let fake = Fake::default();
        let answers = [(VOICE, vec![VOICE_IP]), ("empty.discord.media", vec![])];
        for (host, ips) in answers {
            fake.state().answers.insert(host.into(), ips);
        }
        // A manual method, so that nothing is looked up at startup.
        let settings = Settings {
            mode: Mode::SplitSni,
            services: vec![Service::Discord],
            dns: Dns::Auto,
            server_port: 1,
            voice_proxied: false,
        };
        let listener = TcpListener::bind(ANY).unwrap();
        let socket = dns::bind(ANY).unwrap();
        let raw = [listener.as_raw_socket(), socket.as_raw_socket()];
        let proxy_address = listener.local_addr().unwrap();
        let address = socket.local_addr().unwrap();
        let proxy = Proxy::start(listener, settings, fake.clone()).unwrap();
        dns::start(socket, &proxy).unwrap();
        Self {
            proxy,
            proxy_address,
            dns: address,
            fake,
            raw,
        }
    }
}

fn client(server: SocketAddr) -> UdpSocket {
    let socket = UdpSocket::bind(ANY).unwrap();
    socket.connect(server).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    socket
}

fn receive(socket: &UdpSocket) -> Vec<u8> {
    let mut reply = [0; 1500];
    let count = socket.recv(&mut reply).unwrap();
    reply[..count].to_vec()
}

fn ask(server: SocketAddr, query: &[u8]) -> Vec<u8> {
    let socket = client(server);
    socket.send(query).unwrap();
    let reply = receive(&socket);
    assert_eq!(reply[..2], query[..2], "the id must match");
    reply
}

fn addresses(server: SocketAddr, host: &str) -> Result<Vec<Ipv4Addr>, u8> {
    let reply = ask(server, &build_query(host, 7).unwrap());
    // `parse_answer` drops loopback addresses, so those are read from the end of the reply.
    match reply[3] & 0x0f {
        0 if reply.ends_with(&[127, 0, 0, 1]) => Ok(vec![Ipv4Addr::LOCALHOST]),
        3 => Err(3),
        _ => parse_answer(&reply).map(|answer| answer.ips),
    }
}

#[test]
fn every_kind_of_name_gets_its_answer() {
    let setup = Setup::new();
    let answer = |host| addresses(setup.dns, host);
    let proxy = Ok(vec![Ipv4Addr::LOCALHOST]);
    assert_eq!(answer("discord.com"), proxy);
    assert_eq!(answer("latency.discord.media"), proxy);
    assert_eq!(answer(VOICE), Ok(vec![VOICE_IP]));
    assert_eq!(answer("empty.discord.media"), Err(3));
    assert_eq!(answer("unknown.discord.media"), Err(2));
    assert_eq!(answer("www.roblox.com"), Err(5));
    assert_eq!(answer("example.com"), Err(5));

    // An IPv6 question has no records, so the client uses IPv4.
    let mut query = build_query("discord.com", 9).unwrap();
    let at = query.len() - 3;
    query[at] = 28;
    let reply = ask(setup.dns, &query);
    assert_eq!((reply[3] & 0x0f, reply[7]), (0, 0));
}

#[test]
fn bad_datagrams_are_ignored() {
    let setup = Setup::new();
    let socket = client(setup.dns);
    for datagram in [&[][..], &[0; 16], &[0xff; 40], &[0x3f; 60_000]] {
        socket.send(datagram).unwrap();
    }
    socket
        .set_read_timeout(Some(Duration::from_millis(200)))
        .unwrap();
    let kind = socket.recv(&mut [0; 1500]).unwrap_err().kind();
    assert!(matches!(kind, ErrorKind::TimedOut | ErrorKind::WouldBlock));
    assert!(addresses(setup.dns, "discord.com").is_ok());
}

#[test]
fn repeated_voice_questions_share_work_and_keep_their_own_ids() {
    let setup = Setup::new();
    setup.fake.hold(true);
    let waiting = client(setup.dns);
    for id in 1..=8 {
        waiting.send(&build_query(VOICE, id).unwrap()).unwrap();
    }
    let deadline = Instant::now() + Duration::from_secs(3);
    while setup.fake.state().running == 0 {
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(5));
    }
    assert!(addresses(setup.dns, "discord.com").is_ok());
    let running = setup.fake.state().running;
    setup.fake.hold(false);
    assert_eq!(running, 1);
    let mut ids = Vec::new();
    for _ in 0..8 {
        let reply = receive(&waiting);
        assert_eq!(parse_answer(&reply).unwrap().ips, [VOICE_IP]);
        ids.push(u16::from_be_bytes([reply[0], reply[1]]));
    }
    ids.sort_unstable();
    assert_eq!(ids, (1..=8).collect::<Vec<_>>());
}

#[test]
fn slow_voice_lookups_are_limited_and_block_nobody() {
    let setup = Setup::new();
    setup.fake.hold(true);
    let waiting = client(setup.dns);
    // Concurrent requests for the same name share a lookup. Exercise the
    // worker limit with distinct names so the 32 slots really fill up.
    for i in 0..200 {
        let host = format!("voice{i}.discord.media");
        setup
            .fake
            .state()
            .answers
            .insert(host.clone(), vec![VOICE_IP]);
        waiting.send(&build_query(&host, 1).unwrap()).unwrap();
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    while setup.fake.state().running < 32 {
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(5));
    }
    let start = Instant::now();
    for _ in 0..20 {
        assert!(addresses(setup.dns, "discord.com").is_ok());
    }
    assert!(
        start.elapsed() < Duration::from_millis(500),
        "{:?}",
        start.elapsed()
    );
    assert_eq!(setup.fake.state().running, 32);

    setup.fake.hold(false);
    for _ in 0..32 {
        assert_eq!(parse_answer(&receive(&waiting)).unwrap().ips, [VOICE_IP]);
    }
    // The places are free again.
    assert_eq!(addresses(setup.dns, VOICE), Ok(vec![VOICE_IP]));
}

#[test]
fn an_unreachable_client_causes_no_error() {
    let socket = dns::bind(ANY).unwrap();
    let gone = UdpSocket::bind(ANY).unwrap().local_addr().unwrap();
    socket.send_to(b"answer", gone).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_millis(300)))
        .unwrap();
    let kind = socket.recv(&mut [0; 16]).unwrap_err().kind();
    assert!(
        matches!(kind, ErrorKind::TimedOut | ErrorKind::WouldBlock),
        "{kind:?}"
    );
}

#[test]
fn clients_that_vanish_do_not_disturb_the_listener() {
    let setup = Setup::new();
    // Each answer goes to a closed port. Fifty errors in a row would count as a broken socket.
    for _ in 0..300 {
        let socket = client(setup.dns);
        socket
            .send(&build_query("discord.com", 3).unwrap())
            .unwrap();
    }
    assert!(addresses(setup.dns, "discord.com").is_ok());
    assert_eq!(setup.fake.state().log.len(), 1, "only the start is logged");
}

#[test]
fn stopping_does_not_wait_for_work_in_progress() {
    let setup = Setup::new();
    setup.fake.hold(true);
    let voice = client(setup.dns);
    voice.send(&build_query(VOICE, 1).unwrap()).unwrap();
    // One client says nothing, the other stops in the middle of its ClientHello.
    let silent = TcpStream::connect(setup.proxy_address).unwrap();
    let mut partial = TcpStream::connect(setup.proxy_address).unwrap();
    partial.write_all(&[22, 3, 1, 1, 0]).unwrap();
    thread::sleep(Duration::from_millis(200));

    let start = Instant::now();
    drop(setup.proxy);
    assert!(
        start.elapsed() < Duration::from_secs(1),
        "{:?}",
        start.elapsed()
    );
    TcpListener::bind(setup.proxy_address).expect("the proxy port is free again");
    setup.fake.hold(false);
    drop((silent, partial));
}

fn network(proxy_port: u16, dns: SocketAddrV4) -> Network {
    let tls = TlsClient::new().unwrap();
    Network {
        tls,
        // Answers nothing, so nothing leaves this machine.
        lookup: Box::new(|_, _| None),
        proxy_port,
        dns,
        bridge_port: 0,
        server_port: 1,
        voice_ports: &[],
    }
}

fn manual() -> ServiceConfig {
    ServiceConfig {
        mode: Mode::SplitSni,
        ..ServiceConfig::default()
    }
}

fn folder(name: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    fs::create_dir_all(&folder).unwrap();
    let _ = fs::remove_file(folder.join("VasleshKon.log"));
    folder
}

#[test]
fn a_started_engine_serves_and_frees_its_ports() {
    let engine = Engine::start(&manual(), &folder("dns-engine"), network(0, ANY)).unwrap();
    let local = Ok(vec![Ipv4Addr::LOCALHOST]);
    assert_eq!(addresses(engine.dns_address, "discord.com"), local);
    TcpStream::connect(engine.proxy_address).unwrap();

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap();
    let waited =
        runtime.block_on(async { timeout(Duration::from_millis(300), engine.failed()).await });
    assert!(waited.is_err(), "a healthy engine never reports a failure");

    let address = engine.dns_address;
    drop(engine);
    UdpSocket::bind(address).expect("the DNS port is free again");
}

#[test]
fn the_engine_does_not_start_without_local_dns() {
    let taken = UdpSocket::bind(ANY).unwrap();
    let SocketAddr::V4(address) = taken.local_addr().unwrap() else {
        unreachable!()
    };
    // Finds a free port for the proxy, to check that it is released.
    let port = TcpListener::bind(ANY).unwrap().local_addr().unwrap().port();
    let data = folder("dns-busy");
    let error = Engine::start(&manual(), &data, network(port, address)).err();
    let error = error.expect("a busy DNS port is fatal").to_string();
    assert_eq!(error, "Could not start the local DNS listener.");
    TcpListener::bind((Ipv4Addr::LOCALHOST, port)).expect("the proxy port is free again");
    let log = fs::read_to_string(data.join("VasleshKon.log")).unwrap();
    assert!(log.contains("[!] Could not start local DNS ("), "{log}");
    assert!(!log.contains("os error"), "{log}");
}

/// Closes the sockets behind the proxy's back. Their numbers could be reused by other tests,
/// so this one runs alone: `cargo test -p vk-windows --test dns -- --ignored`
#[test]
#[ignore = "needs a process of its own"]
fn a_broken_listener_ends_the_engine() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap();
    for (index, name) in ["proxy", "local DNS"].into_iter().enumerate() {
        let setup = Setup::new();
        // SAFETY: the number is an open socket. The proxy only gets errors from it afterwards.
        assert_eq!(unsafe { closesocket(setup.raw[index] as usize) }, 0);
        // The proxy may only notice at the next connection or query.
        let _ = TcpStream::connect_timeout(&setup.proxy_address, Duration::from_millis(500))
            .map(|mut socket| socket.read(&mut [0]));
        let start = Instant::now();
        let failed = async { timeout(Duration::from_secs(20), setup.proxy.failed()).await };
        let error = runtime.block_on(failed).expect(name).to_string();
        println!("{error} (after {:?})", start.elapsed());
        assert!(
            error.contains(&format!("The {name} listener stopped")),
            "{error}"
        );
        let state = setup.fake.state();
        assert!(
            state.log.contains(&format!("[!] {error}")),
            "{:?}",
            state.log
        );
    }
}
