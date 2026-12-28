//! Drives the proxy over loopback with local servers in place of the real ones.
//! Every lookup must have an answer here, or Discord hosts fall back to real addresses.
#![cfg(windows)]

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, SocketAddrV4, TcpListener, TcpStream};
use std::os::windows::io::AsRawSocket;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Barrier, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;
use vk_core::config::{Dns, Mode};
use vk_core::hello::{Hello, HelloReader, Step, plan};
use vk_core::methods::{Method, strategies};
use vk_core::resolver::Answer;
use vk_core::services::Service;
use vk_core::session::Probe;
use vk_windows::transport::{Backend, Proxy, Settings, connect, send_steps};
use windows_sys::Win32::Networking::WinSock::{
    MSG_OOB, SO_OOBINLINE, SOL_SOCKET, recv, setsockopt,
};

const HOST: &str = "gateway.discord.gg";
const UPDATE_HOST: &str = "updates.discord.com";
/// Looks like the start of a server handshake.
const REPLY: [u8; 6] = [22, 3, 3, 0, 1, 2];
const ALERT: [u8; 7] = [21, 3, 3, 0, 2, 2, 40];

fn seconds(value: u64) -> Duration {
    Duration::from_secs(value)
}

fn record(kind: u8, data: &[u8]) -> Vec<u8> {
    let mut bytes = vec![kind, 3, 3];
    bytes.extend((data.len() as u16).to_be_bytes());
    bytes.extend(data);
    bytes
}

fn client_hello(host: &str) -> Vec<u8> {
    let size = host.len() as u8;
    let mut body = vec![1, 0, 0, 0, 3, 3];
    body.extend([7; 32]);
    body.extend([0, 0, 2, 0x13, 1, 1, 0, 0, size + 9]);
    body.extend([0, 0, 0, size + 5, 0, size + 3, 0, 0, size]);
    body.extend(host.bytes());
    body[3] = (body.len() - 4) as u8;
    record(22, &body)
}

/// A TLS 1.3 ServerHello and one encrypted record.
fn server_flight() -> Vec<u8> {
    let mut body = vec![2, 0, 0, 0, 3, 3];
    body.extend([9; 32]);
    body.extend([0, 0x13, 1, 0, 0, 6, 0, 43, 0, 2, 3, 4]);
    body[3] = (body.len() - 4) as u8;
    [record(22, &body), record(23, &[1, 2, 3])].concat()
}

/// Reads a whole ClientHello, however it was split.
fn read_hello(mut socket: &TcpStream) -> Option<Hello> {
    let mut reader = HelloReader::default();
    let mut byte = [0];
    loop {
        if socket.read(&mut byte).ok()? == 0 {
            return None;
        }
        if let Some((hello, _)) = reader.push(&byte).ok()? {
            return Some(hello);
        }
    }
}

/// Serves each connection on its own thread. `handler` gets the connection number from zero.
fn serve(address: &str, handler: impl Fn(usize, TcpStream) + Send + Sync + 'static) -> u16 {
    let listener = TcpListener::bind(address).unwrap();
    let port = listener.local_addr().unwrap().port();
    let handler = Arc::new(handler);
    thread::spawn(move || {
        for (number, socket) in listener.incoming().enumerate() {
            let (socket, handler) = (socket.unwrap(), handler.clone());
            thread::spawn(move || handler(number, socket));
        }
    });
    port
}

type ProbeFn = dyn Fn(Mode) -> Probe + Send + Sync;

struct Fake {
    /// Answers in order. The last one repeats.
    answers: Mutex<HashMap<&'static str, Vec<Vec<Ipv4Addr>>>>,
    lookups: Mutex<Vec<String>>,
    saved: Mutex<Vec<Mode>>,
    reload: Mutex<Option<Mode>>,
    log: Mutex<Vec<String>>,
    probe: Box<ProbeFn>,
}

#[derive(Clone)]
struct Shared(Arc<Fake>);

impl Backend for Shared {
    fn lookup(&self, host: &str, order: &[usize]) -> Option<(usize, Answer)> {
        assert_eq!(order.len(), 9);
        self.0.lookups.lock().unwrap().push(host.into());
        let mut answers = self.0.answers.lock().unwrap();
        let list = answers.get_mut(host).expect(host);
        let ips = if list.len() > 1 {
            list.remove(0)
        } else {
            list[0].clone()
        };
        Some((order[0], Answer { ips, ttl: 300 }))
    }

    fn probe(&self, _: &str, _: SocketAddrV4, method: Mode) -> Probe {
        (self.0.probe)(method)
    }

    fn save(&self, method: Mode) {
        self.0.saved.lock().unwrap().push(method);
    }

    fn reload(&self) -> Option<Mode> {
        self.0.reload.lock().unwrap().take()
    }

    fn log(&self, message: &str) {
        self.0.log.lock().unwrap().push(message.into());
    }
}

struct Setup {
    proxy: Proxy,
    address: SocketAddr,
    fake: Arc<Fake>,
}

impl Setup {
    fn new(mode: Mode, port: u16, answers: &[(&'static str, &[&[u8]])]) -> Self {
        Self::with_probe(mode, port, answers, |_| Probe::NoConnect)
    }

    /// `answers` lists the last octets of loopback addresses for each lookup.
    fn with_probe(
        mode: Mode,
        port: u16,
        answers: &[(&'static str, &[&[u8]])],
        probe: impl Fn(Mode) -> Probe + Send + Sync + 'static,
    ) -> Self {
        let local = |octets: &&[u8]| -> Vec<_> {
            octets
                .iter()
                .map(|&n| Ipv4Addr::new(127, 0, 0, n))
                .collect()
        };
        let answers = answers
            .iter()
            .map(|(host, lists)| (*host, lists.iter().map(local).collect()))
            // The automatic check at startup asks for this one.
            .chain([("discord.com", vec![vec![Ipv4Addr::LOCALHOST]])]);
        let fake = Arc::new(Fake {
            answers: Mutex::new(answers.collect()),
            lookups: Mutex::default(),
            saved: Mutex::default(),
            reload: Mutex::default(),
            log: Mutex::default(),
            probe: Box::new(probe),
        });
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let settings = Settings {
            mode,
            services: vec![Service::Discord],
            dns: Dns::Auto,
            server_port: port,
            voice_proxied: false,
        };
        let proxy = Proxy::start(listener, settings, Shared(fake.clone())).unwrap();
        Self {
            proxy,
            address,
            fake,
        }
    }

    fn logged(&self, text: &str) -> usize {
        let log = self.fake.log.lock().unwrap();
        log.iter().filter(|line| line.contains(text)).count()
    }

    fn connect(&self, bytes: &[u8]) -> TcpStream {
        let mut client = TcpStream::connect(self.address).unwrap();
        client.set_read_timeout(Some(seconds(40))).unwrap();
        client.write_all(bytes).unwrap();
        client
    }
}

fn read_exact(mut socket: &TcpStream, count: usize) -> Vec<u8> {
    let mut bytes = vec![0; count];
    socket.read_exact(&mut bytes).unwrap();
    bytes
}

/// Reads until the peer closes. A reset counts as closed.
fn read_rest(mut socket: &TcpStream) -> Vec<u8> {
    let mut bytes = Vec::new();
    if let Err(e) = socket.read_to_end(&mut bytes) {
        assert_eq!(e.kind(), std::io::ErrorKind::ConnectionReset, "{e}");
    }
    bytes
}

fn base64(value: &Value) -> Vec<u8> {
    const DIGITS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let text = value.as_str().unwrap().trim_end_matches('=');
    let (mut bits, mut held, mut bytes) = (0u32, 0, Vec::new());
    for digit in text.bytes() {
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

/// Two ends of a loopback connection: the sender, set up like a server socket, and the receiver.
fn pair() -> (TcpStream, TcpStream) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let SocketAddr::V4(address) = listener.local_addr().unwrap() else {
        unreachable!()
    };
    let sender = connect(address, seconds(3)).unwrap();
    let receiver = listener.accept().unwrap().0;
    receiver.set_read_timeout(Some(seconds(10))).unwrap();
    (sender, receiver)
}

#[test]
fn a_real_socket_sends_the_captured_plans() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/windows/wire-plans.json"
    );
    let text = std::fs::read_to_string(path).unwrap();
    let root: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap();
    let cases = root["cases"].as_array().unwrap();
    assert!(cases.len() >= 42);
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let method = strategies()
            .iter()
            .map(|&mode| Method::Manual(mode))
            .chain([Method::Plain, Method::Packed])
            .find(|method| method.name() == case["strategy"])
            .unwrap();
        let start = case["nameOffset"].as_u64().unwrap() as usize;
        let end = start + case["nameLen"].as_u64().unwrap() as usize;
        let header = base64(&case["hdrB64"]).try_into().unwrap();
        let steps = plan(method, header, &base64(&case["bodyB64"]), start..end).unwrap();

        for inline in [true, false] {
            let (sender, receiver) = pair();
            let socket = receiver.as_raw_socket() as usize;
            let on = i32::from(inline).to_ne_bytes();
            // SAFETY: the socket is open and the option value is a 4-byte integer.
            let set = unsafe { setsockopt(socket, SOL_SOCKET, SO_OOBINLINE, on.as_ptr(), 4) };
            assert_eq!(set, 0);
            let ttl = sender.ttl().unwrap();
            send_steps(&sender, &steps).unwrap();
            assert_eq!(sender.ttl().unwrap(), ttl, "{name}");
            let mut urgent = [0];
            if !inline && !case["urgentB64"].is_null() {
                // SAFETY: the socket is open and the buffer holds one byte.
                let count = unsafe { recv(socket, urgent.as_mut_ptr(), 1, MSG_OOB) };
                assert_eq!(count, 1, "{name}");
                assert_eq!(urgent.to_vec(), base64(&case["urgentB64"]), "{name}");
            }
            sender.shutdown(Shutdown::Write).unwrap();
            let expected = if inline { "inlineB64" } else { "receivedB64" };
            assert_eq!(read_rest(&receiver), base64(&case[expected]), "{name}");
        }
    }
}

#[test]
fn the_ttl_is_low_only_during_the_step_and_after_no_failure() {
    let (sender, _receiver) = pair();
    let earlier = sender.ttl().unwrap();
    assert_ne!(earlier, 1);
    let watched = sender.try_clone().unwrap();
    let steps = [
        Step::LowTtl,
        Step::Wait(Duration::from_millis(200)),
        Step::RestoreTtl,
    ];
    let sending = thread::spawn(move || send_steps(&sender, &steps).map(|()| sender));
    let deadline = Instant::now() + seconds(5);
    while watched.ttl().unwrap() != 1 {
        assert!(Instant::now() < deadline, "the TTL was never lowered");
    }
    let sender = sending.join().unwrap().unwrap();
    assert_eq!(sender.ttl().unwrap(), earlier);

    // The send fails while the TTL is low.
    sender.shutdown(Shutdown::Write).unwrap();
    for step in [Step::Send(vec![1]), Step::SendUrgent(vec![1])] {
        assert!(send_steps(&sender, &[Step::LowTtl, step]).is_err());
        assert_eq!(sender.ttl().unwrap(), earlier);
    }
}

#[test]
fn a_truncated_preview_handshake_retries_before_relaying_to_discord() {
    const MEDIA: &str = "media.discordapp.net";
    let port = serve("127.0.0.2:0", |attempt, mut socket| {
        read_hello(&socket).unwrap();
        if attempt == 0 {
            socket.write_all(&REPLY).unwrap();
        } else {
            socket.write_all(&server_flight()).unwrap();
            socket.write_all(b"image payload").unwrap();
        }
    });
    let setup = Setup::new(Mode::Auto, port, &[(MEDIA, &[&[2]])]);
    let client = setup.connect(&client_hello(MEDIA));
    assert_eq!(read_exact(&client, server_flight().len()), server_flight());
    assert_eq!(read_exact(&client, 13), b"image payload");
}

#[test]
fn attachment_upload_survives_backpressure_and_waits_for_the_reply() {
    const UPLOAD: &str = "discord-attachments-uploads-prd.storage.googleapis.com";
    const BYTES: usize = 43_338;
    let port = serve("127.0.0.2:0", |_, mut socket| {
        read_hello(&socket).unwrap();
        socket.write_all(&REPLY).unwrap();
        thread::sleep(Duration::from_millis(50));
        assert_eq!(read_exact(&socket, BYTES), vec![42; BYTES]);
        socket.write_all(b"ok").unwrap();
    });
    let setup = Setup::new(Mode::Auto, port, &[(UPLOAD, &[&[2]])]);
    let mut client = setup.connect(&client_hello(UPLOAD));
    assert_eq!(read_exact(&client, REPLY.len()), REPLY);
    client.write_all(&vec![42; BYTES]).unwrap();
    assert_eq!(read_exact(&client, 2), b"ok");
}

#[test]
fn relays_both_ways_and_lets_the_server_finish_after_a_half_close() {
    let port = serve("127.0.0.2:0", |_, mut socket| {
        let hello = read_hello(&socket).unwrap();
        assert_eq!(record(22, &hello.body)[5..], client_hello(HOST)[5..]);
        socket.write_all(&REPLY).unwrap();
        // The early bytes came along with the ClientHello.
        assert_eq!(read_exact(&socket, 5), b"early");
        socket.write_all(b"pong").unwrap();
        assert_eq!(read_rest(&socket), b"last");
        thread::sleep(Duration::from_millis(2500));
        socket.write_all(b"still here").unwrap();
    });
    let setup = Setup::new(Mode::Auto, port, &[(HOST, &[&[2]])]);
    let mut client = setup.connect(&[client_hello(HOST), b"early".to_vec()].concat());
    assert_eq!(read_exact(&client, 6), REPLY);
    assert_eq!(read_exact(&client, 4), b"pong");
    client.write_all(b"last").unwrap();
    client.shutdown(Shutdown::Write).unwrap();
    assert_eq!(read_rest(&client), b"still here");
}

#[test]
fn a_finished_server_ends_the_connection_after_the_grace() {
    let port = serve("127.0.0.2:0", |_, mut socket| {
        read_hello(&socket).unwrap();
        socket.write_all(&REPLY).unwrap();
        socket.write_all(b"done").unwrap();
        socket.shutdown(Shutdown::Write).unwrap();
        read_rest(&socket);
    });
    let setup = Setup::new(Mode::Auto, port, &[(HOST, &[&[2]])]);
    let mut client = setup.connect(&client_hello(HOST));
    assert_eq!(read_rest(&client), [&REPLY[..], b"done"].concat());
    let ended = Instant::now();
    while client.write_all(b"x").is_ok() {
        assert!(ended.elapsed() < seconds(5), "the client was never closed");
        thread::sleep(Duration::from_millis(50));
    }
    assert!(ended.elapsed() > seconds(1), "closed without a grace");
}

#[test]
fn a_slow_client_holds_the_server_back_and_loses_nothing() {
    const TOTAL: usize = 64 * 1024 * 1024;
    let sent = Arc::new(AtomicUsize::new(0));
    let counter = sent.clone();
    let port = serve("127.0.0.2:0", move |_, mut socket| {
        read_hello(&socket).unwrap();
        socket.write_all(&REPLY).unwrap();
        let block: Vec<u8> = (0..65536u32).map(|n| (n % 251) as u8).collect();
        for _ in 0..TOTAL / block.len() {
            socket.write_all(&block).unwrap();
            counter.fetch_add(block.len(), Ordering::Relaxed);
        }
    });
    let setup = Setup::new(Mode::Auto, port, &[(HOST, &[&[2]])]);
    let client = setup.connect(&client_hello(HOST));
    assert_eq!(read_exact(&client, 6), REPLY);
    thread::sleep(seconds(1));
    let held = sent.load(Ordering::Relaxed);
    println!(
        "{} KiB in flight while the client does not read",
        held / 1024
    );
    assert!(held < TOTAL / 4, "{held} bytes were accepted");
    let data = read_rest(&client);
    assert_eq!(data.len(), TOTAL);
    let expected = |at: usize| ((at % 65536) % 251) as u8;
    assert!(
        data.iter()
            .enumerate()
            .all(|(at, &byte)| byte == expected(at))
    );
}

#[test]
fn a_reset_ends_the_other_side_at_once() {
    let port = serve("127.0.0.2:0", |_, mut socket| {
        read_hello(&socket).unwrap();
        socket.write_all(&REPLY).unwrap();
        // Closing with unread data sends a reset.
        thread::sleep(Duration::from_millis(300));
    });
    let setup = Setup::new(Mode::Auto, port, &[(HOST, &[&[2]])]);
    let mut client = setup.connect(&client_hello(HOST));
    assert_eq!(read_exact(&client, 6), REPLY);
    client.write_all(b"never read").unwrap();
    let start = Instant::now();
    assert!(read_rest(&client).is_empty());
    assert!(start.elapsed() < Duration::from_millis(1500));
}

#[test]
fn silence_counts_as_a_blocked_method() {
    let port = serve("127.0.0.2:0", |number, mut socket| {
        read_hello(&socket).unwrap();
        if number > 0 {
            socket.write_all(&REPLY).unwrap();
        }
        read_rest(&socket);
    });
    let setup = Setup::new(Mode::Auto, port, &[(HOST, &[&[2]])]);
    let start = Instant::now();
    let client = setup.connect(&client_hello(HOST));
    assert_eq!(read_exact(&client, 6), REPLY);
    let elapsed = start.elapsed();
    assert!((3000..4500).contains(&elapsed.as_millis()), "{elapsed:?}");

    // A single manual method has nothing to fall back to.
    let port = serve("127.0.0.2:0", |_, socket| {
        read_rest(&socket);
    });
    let setup = Setup::new(Mode::TlsRec, port, &[(HOST, &[&[2]])]);
    assert!(read_rest(&setup.connect(&client_hello(HOST))).is_empty());
}

/// Counts connections and answers each ClientHello with an alert.
fn refusing(addresses: &[&str]) -> (u16, Arc<AtomicUsize>) {
    let count = Arc::new(AtomicUsize::new(0));
    let mut port = 0;
    for address in addresses {
        let count = count.clone();
        port = serve(&format!("{address}:{port}"), move |_, mut socket| {
            count.fetch_add(1, Ordering::Relaxed);
            // Some methods are refused before the whole ClientHello has arrived.
            read_hello(&socket);
            let _ = socket.write_all(&ALERT);
            read_rest(&socket);
        });
    }
    (port, count)
}

#[test]
fn every_method_is_tried_once_before_giving_up() {
    let (port, count) = refusing(&["127.0.0.2"]);
    let setup = Setup::new(Mode::Auto, port, &[(HOST, &[&[2]])]);
    let client = setup.connect(&client_hello(HOST));
    assert!(read_rest(&client).is_empty());
    assert_eq!(count.load(Ordering::Relaxed), 19);
}

#[test]
fn an_update_host_stops_after_64_attempts() {
    let all = [
        "127.0.0.2",
        "127.0.0.3",
        "127.0.0.4",
        "127.0.0.5",
        "127.0.0.6",
    ];
    let (port, count) = refusing(&all);
    let setup = Setup::new(Mode::Auto, port, &[(UPDATE_HOST, &[&[2, 3, 4, 5, 6]])]);
    let client = setup.connect(&client_hello(UPDATE_HOST));
    assert!(read_rest(&client).is_empty());
    assert_eq!(count.load(Ordering::Relaxed), 64);
}

#[test]
fn an_update_host_needs_the_whole_flight() {
    let port = serve("127.0.0.2:0", |number, mut socket| {
        read_hello(&socket).unwrap();
        let flight = server_flight();
        // The first connection stalls in the middle of the flight.
        let half = if number == 0 {
            flight.len() - 4
        } else {
            flight.len()
        };
        socket.write_all(&flight[..half]).unwrap();
        if number > 0 {
            socket.write_all(b"after").unwrap();
        } else {
            read_rest(&socket);
        }
    });
    let setup = Setup::new(Mode::Auto, port, &[(UPDATE_HOST, &[&[2]])]);
    let start = Instant::now();
    let client = setup.connect(&client_hello(UPDATE_HOST));
    let expected = [&server_flight()[..], b"after"].concat();
    assert_eq!(read_rest(&client), expected);
    let elapsed = start.elapsed();
    assert!((2200..6000).contains(&elapsed.as_millis()), "{elapsed:?}");
}

#[test]
fn a_dead_address_is_looked_up_again() {
    let port = serve("127.0.0.2:0", |_, mut socket| {
        read_hello(&socket).unwrap();
        socket.write_all(&REPLY).unwrap();
        read_rest(&socket);
    });
    // Nothing listens on the first address.
    let setup = Setup::new(Mode::Auto, port, &[(HOST, &[&[9], &[2]])]);
    let client = setup.connect(&client_hello(HOST));
    assert_eq!(read_exact(&client, 6), REPLY);
    let lookups = setup.fake.lookups.lock().unwrap();
    assert_eq!(lookups.iter().filter(|host| *host == HOST).count(), 2);
}

#[test]
fn a_client_that_leaves_cancels_the_attempt() {
    let (events, seen) = mpsc::channel();
    let port = serve("127.0.0.2:0", move |_, socket| {
        read_hello(&socket).unwrap();
        events.send("hello").unwrap();
        read_rest(&socket);
        events.send("closed").unwrap();
    });
    let setup = Setup::new(Mode::Auto, port, &[(HOST, &[&[2]])]);
    // Bytes that are still unread must not hide the end of the connection.
    let client = setup.connect(&[client_hello(HOST), vec![0; 9000]].concat());
    assert_eq!(seen.recv_timeout(seconds(5)), Ok("hello"));
    drop(client);
    // Far less than the reply timeout of three seconds.
    assert_eq!(seen.recv_timeout(Duration::from_millis(500)), Ok("closed"));
    let next = seen.recv_timeout(seconds(1));
    assert_eq!(next, Err(mpsc::RecvTimeoutError::Timeout));
}

#[test]
fn a_forced_tune_probes_all_methods_at_once_and_saves_the_winner() {
    let port = serve("127.0.0.2:0", |number, mut socket| {
        read_hello(&socket).unwrap();
        let reply: &[u8] = if number == 0 { &ALERT } else { &REPLY };
        socket.write_all(reply).unwrap();
        read_rest(&socket);
    });
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = calls.clone();
    let together = Barrier::new(strategies().len());
    let probe = move |method| {
        match counter.fetch_add(1, Ordering::SeqCst) {
            // The check at startup finds no network, so a forced tune may follow right away.
            0 | 1 => return Probe::NoConnect,
            // The comparison. This only returns once all methods are being probed.
            2..=20 => {
                together.wait();
            }
            _ => {}
        }
        if method == Mode::TlsRec2 {
            Probe::Passed(50)
        } else {
            Probe::Blocked
        }
    };
    let setup = Setup::with_probe(Mode::Auto, port, &[(HOST, &[&[2]])], probe);
    while calls.load(Ordering::SeqCst) < 2 {
        thread::sleep(Duration::from_millis(5));
    }
    let client = setup.connect(&client_hello(HOST));
    assert_eq!(read_exact(&client, 6), REPLY);
    assert_eq!(*setup.fake.saved.lock().unwrap(), [Mode::TlsRec2]);
    // Two at startup, one for each method and one to confirm the winner.
    assert_eq!(calls.load(Ordering::SeqCst), 22);
}

#[test]
fn unwanted_clients_are_closed_without_a_lookup() {
    let setup = Setup::new(Mode::SplitSni, 1, &[]);
    for bytes in [
        client_hello("example.com"),
        client_hello("www.roblox.com"),
        b"GET / HTTP/1.1\r\n\r\n".to_vec(),
    ] {
        assert!(read_rest(&setup.connect(&bytes)).is_empty());
    }
    assert!(setup.fake.lookups.lock().unwrap().is_empty());
}

/// Answers every ClientHello at once and keeps the connection.
fn answering() -> u16 {
    serve("127.0.0.2:0", |_, mut socket| {
        read_hello(&socket).unwrap();
        socket.write_all(&REPLY).unwrap();
        read_rest(&socket);
    })
}

#[test]
fn simultaneous_previews_share_one_cold_dns_query() {
    let host = "media.discordapp.net";
    let setup = Setup::new(Mode::SplitSni, answering(), &[(host, &[&[2]])]);
    let pending = setup.fake.answers.lock().unwrap();
    let clients: Vec<_> = (0..5).map(|_| setup.connect(&client_hello(host))).collect();
    let deadline = Instant::now() + seconds(3);
    while setup.fake.lookups.lock().unwrap().is_empty() {
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(5));
    }
    thread::sleep(Duration::from_millis(80));
    drop(pending);
    for client in clients {
        assert_eq!(read_exact(&client, 6), REPLY);
    }
    assert_eq!(setup.fake.lookups.lock().unwrap().len(), 1);
}

#[test]
fn a_network_change_during_voice_lookup_retries_on_the_new_network() {
    const VOICE: &str = "example.discord.media";
    let setup = Setup::new(Mode::SplitSni, answering(), &[(VOICE, &[&[3], &[2]])]);
    // Pause the lookup after it starts, then change the network under it.
    let pending = setup.fake.answers.lock().unwrap();
    let client = setup.connect(&client_hello(VOICE));
    let deadline = Instant::now() + seconds(3);
    while !setup
        .fake
        .lookups
        .lock()
        .unwrap()
        .iter()
        .any(|name| name == VOICE)
    {
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(5));
    }
    setup.proxy.network_changed();
    drop(pending);
    assert_eq!(read_exact(&client, REPLY.len()), REPLY);
    assert_eq!(
        setup
            .fake
            .lookups
            .lock()
            .unwrap()
            .iter()
            .filter(|name| *name == VOICE)
            .count(),
        2
    );
}

#[test]
fn a_network_change_resets_what_was_learned_once_it_settles() {
    let setup = Setup::new(Mode::Auto, answering(), &[(HOST, &[&[2]])]);
    let open = || {
        let client = setup.connect(&client_hello(HOST));
        assert_eq!(read_exact(&client, 6), REPLY);
        client
    };
    let lookups = || {
        let lookups = setup.fake.lookups.lock().unwrap();
        lookups.iter().filter(|host| *host == HOST).count()
    };
    let old = open();
    open();
    assert_eq!(lookups(), 1);

    let message = "[i] Network changed";
    for _ in 0..3 {
        setup.proxy.network_changed();
        thread::sleep(Duration::from_millis(700));
    }
    // Old addresses are gone at once. The rest waits for two quiet seconds.
    open();
    assert_eq!(lookups(), 2);
    assert_eq!(setup.logged(message), 0);
    thread::sleep(seconds(2));
    assert_eq!(setup.logged(message), 1);
    // Running connections are left alone.
    old.set_nonblocking(true).unwrap();
    let state = (&old).read(&mut [0]).unwrap_err().kind();
    assert_eq!(state, std::io::ErrorKind::WouldBlock);
}

#[test]
fn a_method_saved_by_another_program_is_used() {
    let setup = Setup::new(Mode::Auto, answering(), &[(HOST, &[&[2]])]);
    *setup.fake.reload.lock().unwrap() = Some(Mode::TlsRec);
    let client = setup.connect(&client_hello(HOST));
    assert_eq!(read_exact(&client, 6), REPLY);
    assert_eq!(
        setup.logged(&format!("[+] Discord: {HOST} connected · tlsrec · ")),
        1
    );
}

#[test]
fn the_log_tells_what_happened_without_repeating_itself() {
    let (port, _) = refusing(&["127.0.0.2"]);
    let answers: &[(&'static str, &[&[u8]])] = &[(HOST, &[&[2]]), (UPDATE_HOST, &[&[2]])];
    let setup = Setup::new(Mode::Auto, port, answers);
    for host in [HOST, HOST, UPDATE_HOST, "example.com"] {
        assert!(read_rest(&setup.connect(&client_hello(host))).is_empty());
    }
    assert_eq!(
        setup.logged("started · method: automatic (last: splitsni)"),
        1
    );
    let failed = format!("[!] Discord: {HOST} client connection failed (19 attempts).");
    assert_eq!(setup.logged(&failed), 1);
    let flight =
        format!("[!] {UPDATE_HOST} TLS attempt failed (plain) · server response · TLS alert");
    assert_eq!(setup.logged(&flight), 1);
    assert_eq!(setup.logged("[i] example.com rejected"), 1);
}

#[test]
fn stopping_closes_the_listener_and_the_relays() {
    let port = serve("127.0.0.2:0", |_, mut socket| {
        read_hello(&socket).unwrap();
        socket.write_all(&REPLY).unwrap();
        read_rest(&socket);
    });
    let setup = Setup::new(Mode::Auto, port, &[(HOST, &[&[2]])]);
    let client = setup.connect(&client_hello(HOST));
    assert_eq!(read_exact(&client, 6), REPLY);
    let address = setup.address;
    drop(setup);
    assert!(read_rest(&client).is_empty());
    TcpListener::bind(address).expect("the port is free again");
}

#[test]
#[ignore = "takes 21 seconds"]
fn time_limits_hold_with_a_silent_server() {
    let silent = |address: &str, port: u16| {
        serve(&format!("{address}:{port}"), |_, socket| {
            read_rest(&socket);
        })
    };
    let port = silent("127.0.0.2", 0);
    let answers: &[(&'static str, &[&[u8]])] = &[(HOST, &[&[2]]), (UPDATE_HOST, &[&[2]])];
    let setup = Setup::new(Mode::Auto, port, answers);
    let time = |host| {
        let start = Instant::now();
        assert!(read_rest(&setup.connect(&client_hello(host))).is_empty());
        start.elapsed()
    };
    thread::scope(|scope| {
        let update = scope.spawn(|| time(UPDATE_HOST));
        let (other, update) = (time(HOST), update.join().unwrap());
        println!("update host {update:?}, other host {other:?}");
        // The limit is checked between attempts, so the last one may run over it.
        assert!((11_000..13_500).contains(&update.as_millis()), "{update:?}");
        assert!((20_000..23_500).contains(&other.as_millis()), "{other:?}");
    });
}

/// Threads, private KiB and handles of this process.
fn usage() -> [i64; 3] {
    let query = format!(
        "$p = Get-Process -Id {}; $p.Threads.Count, [long]($p.PrivateMemorySize64 / 1KB), $p.HandleCount",
        std::process::id()
    );
    let output = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &query])
        .output()
        .unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    let numbers: Vec<i64> = text
        .lines()
        .map(|line| line.trim().parse().unwrap())
        .collect();
    numbers.try_into().unwrap()
}

/// Counts the whole process, which also holds both far ends of every connection.
#[test]
#[ignore = "needs a process of its own"]
fn idle_connections_hold_no_threads() {
    let listener = TcpListener::bind("127.0.0.2:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (keep, held) = mpsc::channel();
    // One thread for all, so that the server side adds none.
    thread::spawn(move || {
        for socket in listener.incoming() {
            let mut socket = socket.unwrap();
            read_hello(&socket).unwrap();
            socket.write_all(&REPLY).unwrap();
            keep.send(socket).unwrap();
        }
    });
    let setup = Setup::new(Mode::Auto, port, &[(HOST, &[&[2]])]);
    let open = || {
        let client = setup.connect(&client_hello(HOST));
        assert_eq!(read_exact(&client, 6), REPLY);
        (client, held.recv().unwrap())
    };
    let _first = open();
    thread::sleep(seconds(1));
    let before = usage();
    let mut connections: Vec<_> = (0..200).map(|_| open()).collect();
    thread::sleep(seconds(1));
    let after = usage();
    println!("threads, private KiB, handles: {before:?} -> {after:?}");
    assert!(after[0] <= before[0] + 2, "{before:?} -> {after:?}");
    assert!(after[1] - before[1] < 200 * 32, "{before:?} -> {after:?}");

    for (client, server) in &mut connections {
        client.write_all(b"ping").unwrap();
        assert_eq!(read_exact(server, 4), b"ping");
    }
    drop(connections);
    thread::sleep(seconds(1));
    println!("after closing: {:?}", usage());
}
