//! Drives the resolver race against loopback servers with certificates made for each test.
#![cfg(windows)]

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpListener, TcpStream, UdpSocket};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use rcgen::{
    BasicConstraints, CertificateParams, ExtendedKeyUsagePurpose, IsCa, Issuer, KeyPair,
    KeyUsagePurpose,
};
use rustls::crypto::ring;
use rustls::pki_types::PrivateKeyDer;
use rustls::{ServerConfig, ServerConnection, StreamOwned};
use vk_core::config::Dns;
use vk_core::resolver::{Answer, Endpoint, Resolver, build_query};
use vk_windows::lookup::Resolvers;
use vk_windows::tls::TlsClient;

const HOST: &str = "discord.com";
const ADDRESS: [u8; 4] = [162, 159, 128, 233];
/// Long enough to outlast every timeout under test.
const HOLD: Duration = Duration::from_secs(10);

struct Authority {
    root: Vec<u8>,
    issuer: Issuer<'static, KeyPair>,
}

impl Authority {
    fn new() -> Self {
        let mut params = CertificateParams::default();
        params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        params.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
        let key = KeyPair::generate().unwrap();
        let root = params.self_signed(&key).unwrap().der().to_vec();
        Self {
            root,
            issuer: Issuer::new(params, key),
        }
    }

    #[expect(deprecated, reason = "see TlsClient")]
    fn server_config(&self, name: &str) -> Arc<ServerConfig> {
        let mut params = CertificateParams::new(vec![name.into()]).unwrap();
        params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
        params.use_authority_key_identifier_extension = true;
        let key = KeyPair::generate().unwrap();
        let chain = vec![params.signed_by(&key, &self.issuer).unwrap().der().clone()];
        let key = PrivateKeyDer::try_from(key.serialize_der()).unwrap();
        let builder = ServerConfig::builder_with_provider(Arc::new(ring::default_provider()));
        let builder = builder.with_safe_default_protocol_versions().unwrap();
        let config = builder.with_no_client_auth().with_single_cert(chain, key);
        Arc::new(config.unwrap())
    }

    fn resolvers(&self, table: Vec<Resolver>) -> Resolvers {
        Resolvers::with_table(TlsClient::with_only_root(&self.root).unwrap(), table)
    }
}

type Stream = StreamOwned<ServerConnection, TcpStream>;

fn resolver(endpoint: Endpoint) -> Resolver {
    Resolver {
        name: "test",
        family: Dns::Cloudflare,
        endpoint,
    }
}

/// A DNS over HTTPS server. `handler` gets each request head and writes what it likes.
fn https(
    config: Arc<ServerConfig>,
    handler: impl Fn(&str, &mut Stream) + Send + Sync + 'static,
) -> Resolver {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let handler = Arc::new(handler);
    thread::spawn(move || {
        for socket in listener.incoming() {
            let (socket, handler) = (socket.unwrap(), handler.clone());
            let connection = ServerConnection::new(config.clone()).unwrap();
            thread::spawn(move || {
                let mut stream = StreamOwned::new(connection, socket);
                let mut head = Vec::new();
                let mut byte = [0];
                while !head.ends_with(b"\r\n\r\n") {
                    if !matches!(stream.read(&mut byte), Ok(1)) {
                        return;
                    }
                    head.push(byte[0]);
                }
                handler(std::str::from_utf8(&head).unwrap(), &mut stream);
            });
        }
    });
    let url = format!("https://{address}/dns-query");
    resolver(Endpoint::Https(url.leak()))
}

/// Writes the bytes and ends the connection with close_notify.
fn finish(stream: &mut Stream, bytes: &[u8]) {
    let _ = stream.write_all(bytes);
    stream.conn.send_close_notify();
    let _ = stream.flush();
}

/// A DNS reply to a query for `HOST`.
fn reply(code: u8, addresses: &[[u8; 4]]) -> Vec<u8> {
    let mut packet = build_query(HOST, 0).unwrap();
    packet[2] = 0x81;
    packet[3] = 0x80 | code;
    packet[7] = addresses.len() as u8;
    for address in addresses {
        packet.extend([0xc0, 0x0c, 0, 1, 0, 1, 0, 0, 0, 120, 0, 4]);
        packet.extend(address);
    }
    packet
}

fn http(head: &str, body: &[u8]) -> Vec<u8> {
    let mut bytes = format!("HTTP/1.1 {head}\r\n\r\n").into_bytes();
    bytes.extend(body);
    bytes
}

fn ok(body: &[u8]) -> Vec<u8> {
    http(&format!("200 OK\r\nContent-Length: {}", body.len()), body)
}

/// A server that sends the same bytes to every request.
fn fixed(authority: &Authority, bytes: Vec<u8>) -> Resolver {
    https(authority.server_config("127.0.0.1"), move |_, stream| {
        finish(stream, &bytes)
    })
}

fn silent(authority: &Authority) -> Resolver {
    https(authority.server_config("127.0.0.1"), |_, _| {
        thread::sleep(HOLD)
    })
}

/// A UDP server. `change` edits the reply before it is sent.
fn udp(
    code: u8,
    addresses: &'static [[u8; 4]],
    change: impl Fn(&mut [u8]) + Send + 'static,
) -> Resolver {
    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    let SocketAddr::V4(address) = socket.local_addr().unwrap() else {
        unreachable!()
    };
    thread::spawn(move || {
        let mut query = [0; 512];
        while let Ok((_, from)) = socket.recv_from(&mut query) {
            let mut packet = reply(code, addresses);
            packet[..2].copy_from_slice(&query[..2]);
            change(&mut packet);
            socket.send_to(&packet, from).unwrap();
        }
    });
    resolver(Endpoint::UnencryptedUdp(address))
}

fn silent_udp() -> (UdpSocket, Resolver) {
    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    let port = socket.local_addr().unwrap().port();
    let address = SocketAddrV4::new(Ipv4Addr::LOCALHOST, port);
    (socket, resolver(Endpoint::UnencryptedUdp(address)))
}

fn answer(addresses: &[[u8; 4]]) -> Answer {
    Answer {
        ips: addresses.iter().copied().map(Ipv4Addr::from).collect(),
        ttl: if addresses.is_empty() { 300 } else { 120 },
    }
}

fn timed(resolvers: &Resolvers, order: &[usize]) -> (Option<(usize, Answer)>, Duration) {
    let start = Instant::now();
    (resolvers.lookup(HOST, order), start.elapsed())
}

#[test]
fn the_first_resolver_answers_a_get_request() {
    let ca = Authority::new();
    let (requests, seen) = mpsc::channel();
    let server = https(ca.server_config("127.0.0.1"), move |head, stream| {
        requests.send(head.to_owned()).unwrap();
        finish(stream, &ok(&reply(0, &[ADDRESS])));
    });
    let (result, elapsed) = timed(&ca.resolvers(vec![server, silent(&ca)]), &[0, 1]);
    assert_eq!(result, Some((0, answer(&[ADDRESS]))));
    assert!(elapsed < Duration::from_secs(2), "{elapsed:?}");

    let head = seen.recv().unwrap();
    // The query for discord.com with id 0, in URL base64 without padding.
    assert!(
        head.starts_with("GET /dns-query?dns=AAABAAABAAAAAAAAB2Rpc2NvcmQDY29tAAABAAE HTTP/1.1\r\n"),
        "{head}"
    );
    assert!(
        head.contains("\r\nAccept: application/dns-message\r\n"),
        "{head}"
    );
}

#[test]
fn a_later_wave_wins_when_the_first_is_silent() {
    let ca = Authority::new();
    let table = vec![silent(&ca), fixed(&ca, ok(&reply(0, &[ADDRESS])))];
    let (result, elapsed) = timed(&ca.resolvers(table), &[0, 1]);
    assert_eq!(result, Some((1, answer(&[ADDRESS]))));
    assert!(elapsed >= Duration::from_millis(400), "{elapsed:?}");
    assert!(elapsed < Duration::from_secs(2), "{elapsed:?}");
}

#[test]
fn nine_silent_resolvers_give_up_in_bounded_time() {
    let ca = Authority::new();
    let udp: Vec<_> = (0..2).map(|_| silent_udp()).collect();
    let mut table: Vec<_> = (0..7).map(|_| silent(&ca)).collect();
    table.extend(udp.iter().map(|(_, resolver)| *resolver));
    let (result, elapsed) = timed(&ca.resolvers(table), &[0, 1, 2, 3, 4, 5, 6, 7, 8]);
    assert_eq!(result, None);
    // The last wave starts at 1.2 s and its queries end 2.5 s later.
    assert!(elapsed >= Duration::from_millis(3600), "{elapsed:?}");
    assert!(elapsed < Duration::from_secs(5), "{elapsed:?}");
}

#[test]
fn a_certificate_for_another_address_or_root_is_refused() {
    let ca = Authority::new();
    let good = ok(&reply(0, &[ADDRESS]));
    let wrong = |config| {
        let bytes = good.clone();
        https(config, move |_, stream| finish(stream, &bytes))
    };
    let table = vec![
        wrong(ca.server_config("127.0.0.2")),
        wrong(ca.server_config(HOST)),
        wrong(Authority::new().server_config("127.0.0.1")),
        fixed(&ca, good.clone()),
    ];
    let (result, _) = timed(&ca.resolvers(table), &[0, 1, 2, 3]);
    assert_eq!(result.map(|(index, _)| index), Some(3));
}

#[test]
fn bad_replies_fail_at_once() {
    let ca = Authority::new();
    let body = reply(0, &[ADDRESS]);
    let length = body.len();
    let huge = vec![0; 80_000];
    let cases = [
        ("status 500", http("500 Error\r\nContent-Length: 0", b"")),
        (
            "status 302",
            http("302 Found\r\nLocation: https://other.test/", &body),
        ),
        (
            "declared too large",
            http("200 OK\r\nContent-Length: 100000", &huge),
        ),
        ("endless", http("200 OK", &huge)),
        (
            "endless head",
            [b"HTTP/1.1 200 OK\r\nX: ".as_slice(), &huge].concat(),
        ),
        (
            "short body",
            http(&format!("200 OK\r\nContent-Length: {}", length + 1), &body),
        ),
        (
            "short chunk",
            http("200 OK\r\nTransfer-Encoding: chunked", b"40\r\nabc"),
        ),
        ("bad length", http("200 OK\r\nContent-Length: x", &body)),
        ("not DNS", ok(b"hello")),
        ("server failure", ok(&reply(2, &[]))),
    ];
    for (name, bytes) in cases {
        let (result, elapsed) = timed(&ca.resolvers(vec![fixed(&ca, bytes)]), &[0]);
        assert_eq!(result, None, "{name}");
        assert!(elapsed < Duration::from_secs(2), "{name}: {elapsed:?}");
    }
}

#[test]
fn every_complete_framing_is_read() {
    let ca = Authority::new();
    let body = reply(0, &[ADDRESS]);
    let mut chunked = http("200 OK\r\nTransfer-Encoding: chunked", b"");
    chunked.extend(format!("{:x}\r\n", body.len()).bytes());
    chunked.extend(&body);
    chunked.extend(b"\r\n0\r\n\r\n");
    for bytes in [ok(&body), chunked, http("200 OK", &body)] {
        let (result, _) = timed(&ca.resolvers(vec![fixed(&ca, bytes)]), &[0]);
        assert_eq!(result, Some((0, answer(&[ADDRESS]))));
    }
}

#[test]
fn a_cut_connection_counts_only_when_the_length_was_met() {
    let ca = Authority::new();
    let body = reply(0, &[ADDRESS]);
    // No close_notify: the socket just closes.
    let cut = |bytes: Vec<u8>| {
        https(ca.server_config("127.0.0.1"), move |_, stream| {
            stream.write_all(&bytes).unwrap();
            stream.flush().unwrap();
            stream.sock.shutdown(std::net::Shutdown::Both).unwrap();
        })
    };
    let (result, _) = timed(&ca.resolvers(vec![cut(http("200 OK", &body))]), &[0]);
    assert_eq!(result, None);
    let (result, _) = timed(&ca.resolvers(vec![cut(ok(&body))]), &[0]);
    assert_eq!(result, Some((0, answer(&[ADDRESS]))));
}

/// Both the race and the query thread end at the query timeout. The server sees the second:
/// its writes start to fail.
fn assert_cut(ca: &Authority, server: Resolver, ended: mpsc::Receiver<Duration>) {
    let (result, elapsed) = timed(&ca.resolvers(vec![server]), &[0]);
    assert_eq!(result, None);
    // Without a working hard stop the race only ends at 4.2 s.
    assert!(elapsed >= Duration::from_millis(2400), "{elapsed:?}");
    assert!(elapsed < Duration::from_millis(3500), "{elapsed:?}");
    let connection = ended.recv_timeout(Duration::from_secs(2));
    let connection = connection.expect("the query thread still reads");
    assert!(connection < Duration::from_millis(3500), "{connection:?}");
}

/// Writes one byte every 100 ms until the client is gone, and reports how long that took.
fn trickle(socket: &mut impl Write, start: Instant, ended: &mpsc::Sender<Duration>) {
    while start.elapsed() < HOLD && socket.write_all(b"x").and_then(|()| socket.flush()).is_ok() {
        thread::sleep(Duration::from_millis(100));
    }
    let _ = ended.send(start.elapsed());
}

#[test]
fn a_trickling_reply_is_cut_at_the_query_timeout() {
    let ca = Authority::new();
    let (ended, seen) = mpsc::channel();
    let server = https(ca.server_config("127.0.0.1"), move |_, stream| {
        let start = Instant::now();
        let _ = stream.write_all(&http("200 OK\r\nContent-Length: 1000", b""));
        trickle(stream, start, &ended);
    });
    assert_cut(&ca, server, seen);
}

#[test]
fn a_trickling_handshake_is_cut_at_the_query_timeout() {
    let ca = Authority::new();
    let (ended, seen) = mpsc::channel();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        let start = Instant::now();
        let _ = socket.read(&mut [0; 4096]);
        // The head of a handshake record that never becomes whole. No certificate is needed.
        let _ = socket.write_all(&[22, 3, 3, 0x40, 0]);
        trickle(&mut socket, start, &ended);
    });
    let url = format!("https://{address}/dns-query");
    assert_cut(&ca, resolver(Endpoint::Https(url.leak())), seen);
}

#[test]
fn a_server_that_goes_quiet_late_is_cut_at_the_query_timeout() {
    let ca = Authority::new();
    let server = https(ca.server_config("127.0.0.1"), |_, stream| {
        // One more read starting now would wait long past the deadline.
        thread::sleep(Duration::from_millis(2000));
        let _ = stream.write_all(b"HTTP/1.1 200 OK\r\n");
        let _ = stream.flush();
        thread::sleep(HOLD);
    });
    let (result, elapsed) = timed(&ca.resolvers(vec![server]), &[0]);
    assert_eq!(result, None);
    assert!(elapsed >= Duration::from_millis(2400), "{elapsed:?}");
    assert!(elapsed < Duration::from_millis(3500), "{elapsed:?}");
}

#[test]
fn only_an_encrypted_no_such_name_ends_the_race() {
    let ca = Authority::new();
    let nothing = fixed(&ca, ok(&reply(3, &[])));
    let table = vec![nothing, udp(0, &[ADDRESS], |_| {})];
    let (result, _) = timed(&ca.resolvers(table), &[0, 1]);
    assert_eq!(result, Some((0, answer(&[]))));

    let table = vec![udp(3, &[], |_| {}), fixed(&ca, ok(&reply(0, &[ADDRESS])))];
    let (result, _) = timed(&ca.resolvers(table), &[0, 1]);
    assert_eq!(result, Some((1, answer(&[ADDRESS]))));
}

#[test]
fn a_udp_reply_needs_the_right_id() {
    let ca = Authority::new();
    let table = vec![udp(0, &[ADDRESS], |packet| packet[1] ^= 1)];
    assert_eq!(timed(&ca.resolvers(table), &[0]).0, None);

    let table = vec![udp(0, &[ADDRESS], |_| {})];
    let (result, _) = timed(&ca.resolvers(table), &[0]);
    assert_eq!(result, Some((0, answer(&[ADDRESS]))));
}

#[test]
fn unknown_indexes_and_names_give_nothing() {
    let ca = Authority::new();
    let resolvers = ca.resolvers(vec![udp(0, &[ADDRESS], |_| {})]);
    assert_eq!(resolvers.lookup(HOST, &[]), None);
    assert_eq!(resolvers.lookup(HOST, &[9]), None);
    assert_eq!(resolvers.lookup("a..b", &[0]), None);
}

/// A TXT reply to whatever was asked, with one record per string.
fn txt_reply(records: &[&str]) -> Vec<u8> {
    let mut packet = build_query(HOST, 0).unwrap();
    let end = packet.len();
    packet[end - 3] = 16;
    packet[2] = 0x81;
    packet[3] = 0x80;
    packet[7] = records.len() as u8;
    for record in records {
        let length = record.len() as u8;
        packet.extend([0xc0, 0x0c, 0, 16, 0, 1, 0, 0, 0, 60, 0, length + 1, length]);
        packet.extend(record.bytes());
    }
    packet
}

#[test]
fn txt_records_come_through_the_same_race() {
    let ca = Authority::new();
    let (requests, seen) = mpsc::channel();
    let server = https(ca.server_config("127.0.0.1"), move |head, stream| {
        requests.send(head.to_owned()).unwrap();
        finish(stream, &ok(&txt_reply(&["64500 | US", "more"])));
    });
    let resolvers = ca.resolvers(vec![silent(&ca), server]);
    let result = resolvers.lookup_txt("AS64500.asn.cymru.com", &[0, 1]);
    let records = vec!["64500 | US".to_owned(), "more".to_owned()];
    assert_eq!(result, Some((1, records)));
    // A query of type TXT, not A: the last six bytes are `m`, 0, then type 16 and class 1.
    let head = seen.recv().unwrap();
    assert!(head.contains("bQAAEAAB HTTP/1.1"), "{head}");

    // An encrypted resolver may say there is nothing.
    let resolvers = ca.resolvers(vec![fixed(&ca, ok(&txt_reply(&[])))]);
    assert_eq!(resolvers.lookup_txt(HOST, &[0]), Some((0, Vec::new())));
}
