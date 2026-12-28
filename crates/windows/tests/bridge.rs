//! Drives the update bridge and the assembled engine over loopback.
//! Every lookup has a loopback answer. Tests of the whole engine only make requests that are
//! refused, because its real resolvers accept public addresses only.
#![cfg(windows)]

use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, SocketAddrV4, TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use rcgen::date_time_ymd;
use rustls::version::{TLS12, TLS13};
use rustls::{ServerConfig, ServerConnection, StreamOwned};
use serde_json::Value;
use vk_core::config::{Dns, LogLevel, Mode, ServiceConfig};
use vk_core::discord::Refusal;
use vk_core::resolver::Answer;
use vk_core::services::Service;
use vk_core::session::Probe;
use vk_windows::backend::{Engine, Network};
use vk_windows::bridge;
use vk_windows::tls::TlsClient;
use vk_windows::transport::{Backend, Proxy, Settings};

mod support;
use support::{Authority, Server, finish, folder, send};

const MANIFEST: &str = "GET /distributions/app/manifests/latest HTTP/1.1\r\n\r\n";
const DOWNLOAD: &str = "GET /_dl/dl2.discordapp.net/app/full.distro HTTP/1.1\r\n\r\n";

#[derive(Clone, Default)]
struct Fake {
    log: Arc<Mutex<Vec<String>>>,
}

impl Backend for Fake {
    fn lookup(&self, _: &str, order: &[usize]) -> Option<(usize, Answer)> {
        let ips = vec![Ipv4Addr::new(127, 0, 0, 2)];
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
        self.log.lock().unwrap().push(message.into());
    }
}

struct Setup {
    _proxy: Proxy,
    bridge: SocketAddr,
    fake: Fake,
    requests: Arc<Mutex<Vec<String>>>,
}

impl Setup {
    /// The upstream answers each request with `respond`. The first `refused` connections are cut
    /// before their handshake.
    fn new(
        ca: &Authority,
        config: Arc<ServerConfig>,
        refused: usize,
        respond: impl Fn(&mut Server) + Send + Sync + 'static,
    ) -> Self {
        let listener = TcpListener::bind("127.0.0.2:0").unwrap();
        let server_port = listener.local_addr().unwrap().port();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let (seen, respond) = (requests.clone(), Arc::new(respond));
        let count = AtomicUsize::new(0);
        thread::spawn(move || {
            for socket in listener.incoming() {
                let mut socket = socket.unwrap();
                if count.fetch_add(1, Ordering::Relaxed) < refused {
                    let _ = socket.read(&mut [0; 4096]);
                    continue;
                }
                let (config, seen, respond) = (config.clone(), seen.clone(), respond.clone());
                thread::spawn(move || {
                    let connection = ServerConnection::new(config).unwrap();
                    let mut stream = StreamOwned::new(connection, socket);
                    let mut request = Vec::new();
                    let mut buffer = [0; 1024];
                    while !request.ends_with(b"\r\n\r\n") {
                        match stream.read(&mut buffer) {
                            Ok(count) if count > 0 => request.extend_from_slice(&buffer[..count]),
                            _ => return,
                        }
                    }
                    seen.lock()
                        .unwrap()
                        .push(String::from_utf8(request).unwrap());
                    respond(&mut stream);
                    let _ = stream.sock.shutdown(Shutdown::Write);
                });
            }
        });

        let fake = Fake::default();
        let settings = Settings {
            mode: Mode::Auto,
            services: vec![Service::Discord],
            dns: Dns::Auto,
            server_port,
            voice_proxied: false,
        };
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let proxy = Proxy::start(listener, settings, fake.clone()).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let tls = TlsClient::with_only_root(&ca.root).unwrap();
        bridge::start(listener, &proxy, tls).unwrap();
        Self {
            _proxy: proxy,
            bridge: address,
            fake,
            requests,
        }
    }

    fn get(&self, request: &str) -> String {
        let (reply, end) = exchange(self.bridge, request.as_bytes());
        assert_eq!(end, None);
        String::from_utf8(reply).unwrap()
    }

    fn logged(&self, text: &str) -> bool {
        self.fake
            .log
            .lock()
            .unwrap()
            .iter()
            .any(|line| line.contains(text))
    }
}

/// Sends a request, ends the sending side and reads everything. Also says how it ended.
fn exchange(bridge: SocketAddr, request: &[u8]) -> (Vec<u8>, Option<ErrorKind>) {
    let mut client = TcpStream::connect(bridge).unwrap();
    client
        .set_read_timeout(Some(Duration::from_secs(30)))
        .unwrap();
    // The bridge may answer and close before it has read everything.
    let _ = client.write_all(request);
    let _ = client.shutdown(Shutdown::Write);
    let mut reply = Vec::new();
    let end = client.read_to_end(&mut reply).err().map(|e| e.kind());
    (reply, end)
}

fn refusal(refusal: Refusal) -> String {
    String::from_utf8(refusal.response()).unwrap()
}

#[test]
fn the_manifest_is_fetched_and_points_back_at_the_bridge() {
    let ca = Authority::new();
    let body =
        r#"{"url":"https://dl2.discordapp.net/app/full.distro","other":"https://example.com/"}"#;
    let framings: [fn(&str) -> String; 3] = [
        |body| format!("Content-Length: {}\r\n\r\n{body}", body.len()),
        |body| {
            let (a, b) = body.split_at(20);
            format!(
                "Transfer-Encoding: chunked\r\n\r\n14\r\n{a}\r\n{:x}\r\n{b}\r\n0\r\n\r\n",
                b.len()
            )
        },
        |body| format!("\r\n{body}"),
    ];
    for frame in framings {
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nSet-Cookie: secret\r\n{}",
            frame(body)
        );
        let setup = Setup::new(&ca, ca.good(), 0, move |stream| {
            send(stream, response.as_bytes());
            finish(stream);
        });
        let port = setup.bridge.port();
        let expected = body.replace(
            "https://dl2.discordapp.net/",
            &format!("http://127.0.0.1:{port}/_dl/dl2.discordapp.net/"),
        );
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
             Connection: close\r\n\r\n",
            expected.len()
        );
        assert_eq!(setup.get(MANIFEST), head + &expected);
        assert!(
            setup.logged("[+] Discord update bridge (TLS 1.3): updates.discord.com · splitsni")
        );
    }
}

#[test]
fn a_download_keeps_its_range_and_every_byte() {
    let ca = Authority::new();
    let body: Arc<Vec<u8>> = Arc::new((0..3_000_000u32).map(|n| (n % 251) as u8).collect());
    let sent = body.clone();
    let setup = Setup::new(&ca, ca.good(), 0, move |stream| {
        let head = format!(
            "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 5-3000004/9000000\r\n\
             Content-Length: {}\r\n\r\n",
            sent.len()
        );
        send(stream, head.as_bytes());
        send(stream, &sent);
        // Anything after the promised length must not be passed on.
        send(stream, b"extra");
        finish(stream);
    });
    let request = "GET /_dl/dl2.discordapp.net/app/full.distro?x=1 HTTP/1.1\r\nHost: 127.0.0.1\r\n\
                   Range: bytes=5-3000004\r\nCookie: secret\r\n\r\n";
    let (reply, end) = exchange(setup.bridge, request.as_bytes());
    assert_eq!(end, None);
    let head = "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 5-3000004/9000000\r\n\
                Content-Length: 3000000\r\nConnection: close\r\n\r\n";
    assert_eq!(reply[..head.len()], *head.as_bytes());
    assert!(reply[head.len()..] == body[..], "{} bytes", reply.len());
    let expected = "GET /app/full.distro?x=1 HTTP/1.1\r\nHost: dl2.discordapp.net\r\n\
                    User-Agent: Discord-Updater/1\r\nRange: bytes=5-3000004\r\n\
                    Accept-Encoding: identity\r\nConnection: close\r\n\r\n";
    assert_eq!(*setup.requests.lock().unwrap(), [expected]);
}

#[test]
fn head_chunked_and_open_ended_downloads_pass_through() {
    let ca = Authority::new();
    let setup = Setup::new(&ca, ca.good(), 0, |stream| {
        send(stream, b"HTTP/1.1 200 OK\r\nContent-Length: 5000\r\n\r\n");
        finish(stream);
    });
    let expected = "HTTP/1.1 200 OK\r\nContent-Length: 5000\r\nConnection: close\r\n\r\n";
    assert_eq!(setup.get(&DOWNLOAD.replace("GET", "HEAD")), expected);

    let setup = Setup::new(&ca, ca.good(), 0, |stream| {
        send(
            stream,
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n0\r\n\r\n",
        );
        finish(stream);
    });
    let expected = "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n\
                    3\r\nabc\r\n0\r\n\r\n";
    assert_eq!(setup.get(DOWNLOAD), expected);

    let setup = Setup::new(&ca, ca.good(), 0, |stream| {
        send(stream, b"HTTP/1.1 200 OK\r\n\r\nto the end");
        finish(stream);
    });
    let expected = "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\nto the end";
    assert_eq!(setup.get(DOWNLOAD), expected);
}

#[test]
fn a_cut_response_never_looks_whole() {
    let ca = Authority::new();
    let cut = |response: &'static [u8]| {
        Setup::new(&ca, ca.good(), 0, move |stream| send(stream, response))
    };
    // Nothing was sent to the client yet, so it gets a proper error.
    let incomplete = refusal(Refusal::IncompleteResponse);
    let manifests: [&[u8]; 4] = [
        b"",
        b"HTTP/1.1 200 OK\r\nContent-Le",
        b"HTTP/1.1 200 OK\r\nContent-Length: 50\r\n\r\n{\"half\":",
        b"HTTP/1.1 200 OK\r\n\r\n{\"half\":",
    ];
    for response in manifests {
        assert_eq!(cut(response).get(MANIFEST), incomplete);
    }
    // The download has started, so only a reset can say that it is not complete.
    let downloads: [&[u8]; 2] = [
        b"HTTP/1.1 200 OK\r\n\r\nhalf",
        b"HTTP/1.1 200 OK\r\nContent-Length: 50\r\n\r\nhalf",
    ];
    for response in downloads {
        let setup = cut(response);
        let (_, end) = exchange(setup.bridge, DOWNLOAD.as_bytes());
        assert_eq!(end, Some(ErrorKind::ConnectionReset));
        assert!(setup.logged("[!] Discord TLS 1.3 update bridge error"));
    }
}

#[test]
fn stopping_ends_a_running_download() {
    let ca = Authority::new();
    let setup = Setup::new(&ca, ca.good(), 0, |stream| {
        send(
            stream,
            b"HTTP/1.1 200 OK\r\nContent-Length: 1000000000\r\n\r\n",
        );
        while stream
            .write_all(&[7; 1000])
            .and_then(|()| stream.flush())
            .is_ok()
        {
            thread::sleep(Duration::from_millis(20));
        }
    });
    let mut client = TcpStream::connect(setup.bridge).unwrap();
    client
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    client.write_all(DOWNLOAD.as_bytes()).unwrap();
    client.read_exact(&mut [0; 2000]).unwrap();
    drop(setup);
    let start = std::time::Instant::now();
    assert!(client.read_to_end(&mut Vec::new()).is_err());
    assert!(start.elapsed() < Duration::from_secs(1));
}

#[test]
fn an_oversized_manifest_is_dropped() {
    let ca = Authority::new();
    let setup = Setup::new(&ca, ca.good(), 0, |stream| {
        send(
            stream,
            b"HTTP/1.1 200 OK\r\nContent-Length: 5000000\r\n\r\n",
        );
        send(stream, &vec![b'x'; 5_000_000]);
        finish(stream);
    });
    let (reply, _) = exchange(setup.bridge, MANIFEST.as_bytes());
    assert!(reply.is_empty());
}

#[test]
fn a_server_that_cannot_be_trusted_stays_a_failure() {
    let ca = Authority::new();
    let names = ["updates.discord.com"];
    let configs = [
        Authority::new().good(),
        ca.config(&["discord.com"], &TLS13, |_| {}),
        ca.config(&names, &TLS13, |p| p.not_after = date_time_ymd(2020, 1, 1)),
        ca.config(&names, &TLS12, |_| {}),
    ];
    for config in configs {
        let setup = Setup::new(&ca, config, 0, |stream| {
            send(stream, b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n");
        });
        assert_eq!(setup.get(MANIFEST), refusal(Refusal::ConnectFailed));
        assert!(setup.requests.lock().unwrap().is_empty());
        assert!(setup.logged("[!] Discord TLS 1.3 update bridge could not connect"));
    }
}

#[test]
fn a_blocked_method_leads_to_the_next_which_is_remembered() {
    let ca = Authority::new();
    let setup = Setup::new(&ca, ca.good(), 1, |stream| {
        send(stream, b"HTTP/1.1 204 No Content\r\n\r\n");
        finish(stream);
    });
    for _ in 0..2 {
        assert!(setup.get(MANIFEST).starts_with("HTTP/1.1 204"));
    }
    assert!(setup.logged("updates.discord.com · split2 ·"));
    assert!(!setup.logged("updates.discord.com · splitsni ·"));
}

fn base64(text: &str) -> Vec<u8> {
    const DIGITS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let (mut bits, mut held, mut bytes) = (0u32, 0, Vec::new());
    for digit in text.trim_end_matches('=').bytes() {
        let digit = DIGITS.iter().position(|&d| d == digit).unwrap();
        bits = bits << 6 | digit as u32;
        held += 6;
        if held >= 8 {
            held -= 8;
            bytes.push((bits >> held) as u8);
        }
    }
    bytes
}

/// No resolvers, and a manual method so that nothing is looked up at startup.
fn offline(proxy_port: u16, bridge_port: u16) -> (ServiceConfig, Network) {
    let tls = TlsClient::with_only_root(&Authority::new().root).unwrap();
    let config = ServiceConfig {
        mode: Mode::SplitSni,
        services: vec![Service::Discord],
        ..ServiceConfig::default()
    };
    let network = Network {
        tls,
        lookup: Box::new(|_, _| None),
        proxy_port,
        dns: SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0),
        bridge_port,
        server_port: 1,
        voice_ports: &[],
    };
    (config, network)
}

#[test]
fn refused_requests_match_the_captured_replies() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/windows/bridge-errors.json"
    );
    let text = fs::read_to_string(path).unwrap();
    let root: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap();
    let ca = Authority::new();
    let setup = Setup::new(&ca, ca.good(), 0, |_| {});
    let cases = root["cases"].as_array().unwrap();
    assert!(cases.len() >= 42);
    for case in cases {
        let request = base64(case["requestB64"].as_str().unwrap());
        let (reply, _) = exchange(setup.bridge, &request);
        let reply = String::from_utf8(reply).unwrap();
        if case["reset"] == true {
            // The original closed with unread input, and the reset destroyed its reply.
            let refused = reply.is_empty() || reply.starts_with("HTTP/1.1 40");
            assert!(refused, "{}: {reply}", case["name"]);
        } else {
            assert_eq!(case["reply"], reply, "{}", case["name"]);
        }
    }
    assert!(setup.requests.lock().unwrap().is_empty());
    assert!(!setup.logged("could not connect"));
}

#[test]
fn the_engine_starts_stops_and_logs() {
    let data = folder("engine");
    let (config, network) = offline(0, 0);
    let engine = Engine::start(&config, &data, network).unwrap();
    let addresses = [engine.proxy_address, engine.bridge_address.unwrap()];
    for address in addresses {
        TcpStream::connect(address).unwrap();
    }
    drop(engine);
    for address in addresses {
        TcpListener::bind(address).expect("the port is free again");
    }
    let log = fs::read_to_string(data.join("VasleshKon.log")).unwrap();
    let lines: Vec<_> = log.lines().map(|line| &line[9..]).collect();
    assert!(lines[0].starts_with("[+] VasleshKon "), "{lines:?}");
    assert!(lines[0].ends_with(" started · method: splitsni (manual)"));
    let port = addresses[1].port();
    let ready = format!("[+] Discord TLS 1.3 update bridge ready (127.0.0.1:{port}).");
    assert_eq!(lines[1..], [ready]);
}

#[test]
fn a_busy_port_stops_the_proxy_but_not_the_bridge() {
    let taken = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = taken.local_addr().unwrap().port();
    let data = folder("busy");
    let (config, network) = offline(0, port);
    let engine = Engine::start(&config, &data, network).unwrap();
    assert_eq!(engine.bridge_address, None);
    TcpStream::connect(engine.proxy_address).unwrap();

    let (config, network) = offline(port, 0);
    assert!(Engine::start(&config, &data, network).is_err());
    let log = fs::read_to_string(data.join("VasleshKon.log")).unwrap();
    assert!(log.contains("update bridge (127.0.0.1:"));
    assert!(log.contains("could not open. Another app may be using this port"));
    assert!(!log.contains("os error"), "{log}");
}

#[test]
fn the_bridge_follows_the_settings() {
    let address = |change: fn(&mut ServiceConfig)| {
        let (mut config, network) = offline(0, 0);
        config.log = LogLevel::Problems;
        change(&mut config);
        let engine = Engine::start(&config, &folder("settings"), network).unwrap();
        engine.bridge_address
    };
    assert!(address(|_| {}).is_some());
    assert_eq!(address(|c| c.bridge = false), None);
    assert_eq!(address(|c| c.services = vec![Service::Roblox]), None);
}
