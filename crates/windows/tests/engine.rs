//! The assembled engine on loopback: real files, log, TLS, method search, proxy, DNS and bridge.
//! Only the resolvers are replaced, and they answer every host with a loopback address.
#![cfg(windows)]

use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, SocketAddrV4, TcpListener, TcpStream, UdpSocket};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use rustls::{ServerConfig, ServerConnection, StreamOwned};
use vk_core::config::{Mode, ServiceConfig};
use vk_core::methods::{Method, parse_saved};
use vk_core::resolver::{Answer, build_query};
use vk_core::services::Service;
use vk_windows::backend::{Engine, Network};
use vk_windows::tls::{TlsClient, TlsStream, Versions};

mod support;
use support::{Authority, Server, finish, folder, send};

const LIMIT: Duration = Duration::from_secs(20);

fn pattern(at: usize) -> u8 {
    (at % 251) as u8
}

/// Whether the first TLS record holds only a part of the ClientHello.
fn is_split(socket: &TcpStream) -> bool {
    let mut start = [0; 9];
    while socket.peek(&mut start).is_ok_and(|count| count > 0) {
        let [_, _, _, a, b, kind, c, d, e] = start;
        // A record of fewer than four bytes hides the length, so it is a split one as well.
        let record = usize::from(u16::from_be_bytes([a, b]));
        if kind != 0 {
            let message = u32::from_be_bytes([0, c, d, e]) as usize;
            if record < 4 || message + 4 > record {
                return true;
            }
            if e != 0 || d != 0 {
                return false;
            }
        }
        thread::sleep(Duration::from_millis(1));
    }
    false
}

/// `GET /bytes/N` sends N bytes, slowly from 1 MB on. Everything else gets a short answer.
fn respond(stream: &mut Server) {
    let mut request = Vec::new();
    let mut buffer = [0; 1024];
    while !request.ends_with(b"\r\n\r\n") {
        match stream.read(&mut buffer) {
            Ok(count) if count > 0 => request.extend_from_slice(&buffer[..count]),
            _ => return,
        }
    }
    let request = String::from_utf8(request).unwrap();
    let path = request.split(' ').nth(1).unwrap();
    if let Some(size) = path.strip_prefix("/bytes/") {
        let size: usize = size.parse().unwrap();
        send(
            stream,
            format!("HTTP/1.1 200 OK\r\nContent-Length: {size}\r\n\r\n").as_bytes(),
        );
        let body: Vec<u8> = (0..size).map(pattern).collect();
        for block in body.chunks(16 * 1024) {
            if stream
                .write_all(block)
                .and_then(|()| stream.flush())
                .is_err()
            {
                return;
            }
            if size >= 1_000_000 {
                thread::sleep(Duration::from_millis(50));
            }
        }
    } else {
        let body = "https://dl2.discordapp.net/file";
        let size = body.len();
        let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {size}\r\n\r\n");
        send(stream, (head + body).as_bytes());
    }
    finish(stream);
}

/// Real servers behind an optional filter that cuts every unsplit ClientHello.
fn upstream(address: &str, config: &Arc<ServerConfig>, filtered: bool) -> u16 {
    let listener = TcpListener::bind(address).unwrap();
    let port = listener.local_addr().unwrap().port();
    let config = config.clone();
    thread::spawn(move || {
        for socket in listener.incoming() {
            let (socket, config) = (socket.unwrap(), config.clone());
            thread::spawn(move || {
                if filtered && !is_split(&socket) {
                    return;
                }
                let connection = ServerConnection::new(config).unwrap();
                let mut stream = StreamOwned::new(connection, socket);
                respond(&mut stream);
                let _ = stream.sock.shutdown(Shutdown::Write);
            });
        }
    });
    port
}

struct Setup {
    engine: Engine,
    client: TlsClient,
    data: PathBuf,
    /// The last octet of the address every lookup returns.
    octet: Arc<AtomicU8>,
    lookups: Arc<Mutex<HashMap<String, usize>>>,
}

impl Setup {
    fn new(name: &str, ca: &Authority, mode: Mode, server_port: u16, bridge_port: u16) -> Self {
        Self::with_voice(name, ca, mode, server_port, bridge_port, &[])
    }

    fn with_voice(
        name: &str,
        ca: &Authority,
        mode: Mode,
        server_port: u16,
        bridge_port: u16,
        voice_ports: &'static [u16],
    ) -> Self {
        let data = folder(name);
        let _ = fs::remove_file(data.join("VasleshKon-strategy.txt"));
        let config = ServiceConfig {
            mode,
            services: vec![Service::Discord],
            ..ServiceConfig::default()
        };
        let octet = Arc::new(AtomicU8::new(2));
        let lookups: Arc<Mutex<HashMap<String, usize>>> = Arc::default();
        let (current, counts) = (octet.clone(), lookups.clone());
        let tls = TlsClient::with_only_root(&ca.root).unwrap();
        let network = Network {
            tls: tls.clone(),
            lookup: Box::new(move |host, order| {
                *counts.lock().unwrap().entry(host.into()).or_default() += 1;
                let ips = vec![Ipv4Addr::new(127, 0, 0, current.load(Ordering::SeqCst))];
                Some((order[0], Answer { ips, ttl: 300 }))
            }),
            proxy_port: 0,
            dns: SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0),
            bridge_port,
            server_port,
            voice_ports,
        };
        Self {
            engine: Engine::start(&config, &data, network).unwrap(),
            client: tls,
            data,
            octet,
            lookups,
        }
    }

    fn lookups(&self, host: &str) -> usize {
        self.lookups.lock().unwrap().get(host).copied().unwrap_or(0)
    }

    fn log(&self) -> String {
        fs::read_to_string(self.data.join("VasleshKon.log")).unwrap_or_default()
    }

    fn logged(&self, text: &str) -> usize {
        self.log()
            .lines()
            .filter(|line| line.contains(text))
            .count()
    }

    fn wait_for(&self, text: &str, count: usize) {
        let deadline = Instant::now() + LIMIT;
        while self.logged(text) < count {
            assert!(Instant::now() < deadline, "no {text:?} in\n{}", self.log());
            thread::sleep(Duration::from_millis(20));
        }
    }

    /// Does what a browser does: asks local DNS, connects there and starts TLS with the host.
    fn open(&self, host: &str) -> TlsStream {
        self.open_at(host, self.engine.proxy_address)
    }

    fn open_at(&self, host: &str, proxy: SocketAddr) -> TlsStream {
        let local = UdpSocket::bind("127.0.0.1:0").unwrap();
        local.set_read_timeout(Some(LIMIT)).unwrap();
        let query = build_query(host, 5).unwrap();
        local.send_to(&query, self.engine.dns_address).unwrap();
        let mut reply = [0; 512];
        let count = local.recv(&mut reply).unwrap();
        assert!(reply[..count].ends_with(&[127, 0, 0, 1]), "{host}");

        let socket = TcpStream::connect(proxy).unwrap();
        let versions = Versions::Tls13;
        self.client
            .handshake(socket, host, Method::Plain, versions, LIMIT)
            .unwrap_or_else(|e| panic!("{host}: {e}\n{}", self.log()))
    }

    fn get(&self, host: &str, path: &str) -> Vec<u8> {
        read_body(request(self.open(host), host, path))
    }
}

fn request(mut stream: TlsStream, host: &str, path: &str) -> TlsStream {
    write!(stream, "GET {path} HTTP/1.1\r\nHost: {host}\r\n\r\n").unwrap();
    stream
}

/// Reads to the end, which has to be a proper one.
fn read_body(mut stream: TlsStream) -> Vec<u8> {
    let mut reply = Vec::new();
    stream.read_to_end(&mut reply).unwrap();
    let head = reply.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
    reply.split_off(head)
}

fn is_pattern(body: &[u8], size: usize) -> bool {
    body.len() == size
        && body
            .iter()
            .enumerate()
            .all(|(at, &byte)| byte == pattern(at))
}

/// Methods that put the ClientHello into more than one TLS record.
const SPLITTING: [Mode; 7] = [
    Mode::TlsRec,
    Mode::TlsRecMid,
    Mode::TlsRec2,
    Mode::OobTls,
    Mode::DisorderTls,
    Mode::RecFrag,
    Mode::Multi,
];

#[test]
fn a_filtered_network_is_learned_and_then_just_works() {
    let ca = Authority::new();
    let port = upstream("127.0.0.2:0", &ca.good(), true);
    let setup = Setup::new("engine-filtered", &ca, Mode::Auto, port, 0);
    // The default method is cut, so the engine compares all of them with real requests.
    setup.wait_for("[+] Connection ready · method: ", 1);
    assert_eq!(setup.logged("splitsni failed on this network"), 1);
    let saved = fs::read(setup.data.join("VasleshKon-strategy.txt")).unwrap();
    let method = parse_saved(&saved).unwrap();
    assert!(SPLITTING.contains(&method), "{method:?}");

    // Verified TLS from end to end, on the first attempt.
    let body = setup.get("gateway.discord.gg", "/bytes/300000");
    assert!(is_pattern(&body, 300_000));
    let name = method.name();
    let line = format!("[+] Discord: gateway.discord.gg connected · {name} · ");
    assert_eq!(setup.logged(&line), 1);

    // The updater goes through the same filter on its own TLS 1.3 connection.
    let bridge = setup.engine.bridge_address.unwrap();
    let mut updater = TcpStream::connect(bridge).unwrap();
    updater
        .write_all(b"GET /distributions/app HTTP/1.1\r\n\r\n")
        .unwrap();
    let mut reply = String::new();
    updater.read_to_string(&mut reply).unwrap();
    let expected = format!(
        "http://127.0.0.1:{}/_dl/dl2.discordapp.net/file",
        bridge.port()
    );
    assert!(
        reply.starts_with("HTTP/1.1 200") && reply.ends_with(&expected),
        "{reply}"
    );
    assert_eq!(
        setup.logged("[+] Discord update bridge (TLS 1.3): updates.discord.com"),
        1
    );
}

/// Discord's voice servers sit behind the same filter, but on ports of their own.
#[test]
fn voice_passes_the_filter_on_its_own_port() {
    const PORT: u16 = 2087;
    let ca = Authority::new();
    let config = ca.good();
    let port = upstream("127.0.0.2:0", &config, true);
    upstream("127.0.0.2:2087", &config, true);
    let setup = Setup::with_voice("engine-voice", &ca, Mode::TlsRec, port, 0, &[PORT]);
    let voice = SocketAddr::from((Ipv4Addr::LOCALHOST, PORT));
    let host = "gateway.discord.media";
    let stream = setup.open_at(host, voice);
    let body = read_body(request(stream, host, "/bytes/300000"));
    assert!(is_pattern(&body, 300_000));
    assert_eq!(setup.logged("gateway.discord.media connected · tlsrec"), 1);

    // Nothing else of Discord may use the voice port.
    let mut socket = TcpStream::connect(voice).unwrap();
    let hello = setup.client.handshake(
        socket.try_clone().unwrap(),
        "gateway.discord.gg",
        Method::Plain,
        Versions::Tls13,
        LIMIT,
    );
    assert!(hello.is_err());
    let _ = socket.read(&mut [0]);
}

#[test]
fn a_network_change_keeps_running_traffic_and_moves_new_traffic() {
    let ca = Authority::new();
    let config = ca.good();
    let port = upstream("127.0.0.2:0", &config, false);
    let setup = Setup::new("engine-change", &ca, Mode::Auto, port, 0);
    let ready = "[+] Connection ready · method: ";
    setup.wait_for(ready, 1);

    // About ten seconds of data, which outlasts the change below.
    let host = "gateway.discord.gg";
    let old = request(setup.open(host), host, "/bytes/3000000");
    let reading = thread::spawn(move || read_body(old));

    // The new network only knows another server, which wants a split ClientHello.
    upstream(&format!("127.0.0.3:{port}"), &config, true);
    setup.octet.store(3, Ordering::SeqCst);
    setup.engine.network_changed();
    setup.wait_for("[i] Network changed", 1);
    setup.wait_for(ready, 2);
    assert!(
        !reading.is_finished(),
        "the transfer has to run during the change"
    );
    assert!(is_pattern(&setup.get(host, "/bytes/1000"), 1000));
    assert_eq!(setup.lookups(host), 2);

    let saved = fs::read(setup.data.join("VasleshKon-strategy.txt")).unwrap();
    assert!(SPLITTING.contains(&parse_saved(&saved).unwrap()));
    assert!(is_pattern(&reading.join().unwrap(), 3_000_000));
}

#[test]
fn a_method_from_another_process_is_picked_up() {
    let ca = Authority::new();
    let port = upstream("127.0.0.2:0", &ca.good(), false);
    let setup = Setup::new("engine-reload", &ca, Mode::Auto, port, 0);
    setup.wait_for("[+] Connection ready · method: splitsni", 1);
    let file = setup.data.join("VasleshKon-strategy.txt");
    let script = format!(
        "[IO.File]::WriteAllText('{}', 'v9:tlsrec2')",
        file.display()
    );
    let written = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .status()
        .unwrap();
    assert!(written.success());
    // The file is looked at once every ten seconds.
    thread::sleep(Duration::from_millis(10_500));
    setup.get("status.discord.com", "/");
    assert_eq!(setup.logged("status.discord.com connected · tlsrec2 · "), 1);
}

#[test]
fn a_taken_bridge_port_leaves_everything_else_working() {
    let ca = Authority::new();
    let port = upstream("127.0.0.2:0", &ca.good(), false);
    let taken = TcpListener::bind("127.0.0.1:0").unwrap();
    let bridge_port = taken.local_addr().unwrap().port();
    let setup = Setup::new("engine-bridge", &ca, Mode::Auto, port, bridge_port);
    assert_eq!(setup.engine.bridge_address, None);
    let line =
        format!("[!] Discord TLS 1.3 update bridge (127.0.0.1:{bridge_port}) failed to start");
    assert_eq!(setup.logged(&line), 1);
    assert!(is_pattern(&setup.get("discord.com", "/bytes/5000"), 5000));
}

#[test]
fn stopping_under_load_is_quick_and_complete() {
    let ca = Authority::new();
    let port = upstream("127.0.0.2:0", &ca.good(), false);
    let setup = Setup::new("engine-stop", &ca, Mode::Auto, port, 0);
    setup.wait_for("[+] Connection ready", 1);
    let bridge = setup.engine.bridge_address.unwrap();
    let addresses = [setup.engine.proxy_address, bridge];
    let dns: SocketAddr = setup.engine.dns_address;

    // Forty transfers of about a minute through the proxy, ten through the bridge.
    let host = "gateway.discord.gg";
    let mut readers = Vec::new();
    for _ in 0..40 {
        let mut stream = request(setup.open(host), host, "/bytes/20000000");
        stream.read_exact(&mut [0; 1000]).unwrap();
        readers.push(thread::spawn(move || {
            stream.read_to_end(&mut Vec::new()).is_err()
        }));
    }
    for _ in 0..10 {
        let mut client = TcpStream::connect(bridge).unwrap();
        let line = b"GET /_dl/dl2.discordapp.net/bytes/20000000 HTTP/1.1\r\n\r\n";
        client.write_all(line).unwrap();
        client.read_exact(&mut [0; 1000]).unwrap();
        readers.push(thread::spawn(move || {
            client.read_to_end(&mut Vec::new()).is_err()
        }));
    }

    let start = Instant::now();
    drop(setup.engine);
    let stopped = start.elapsed();
    for reader in readers {
        assert!(
            reader.join().unwrap(),
            "a cut transfer must not look complete"
        );
    }
    println!(
        "stopped in {stopped:?}, last client after {:?}",
        start.elapsed()
    );
    assert!(start.elapsed() < Duration::from_secs(5));
    for address in addresses {
        TcpListener::bind(address).expect("the port is free again");
    }
    UdpSocket::bind(dns).expect("the DNS port is free again");
}
