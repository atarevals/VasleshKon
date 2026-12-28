//! Drives the TLS client against loopback servers with certificates made for each test.
#![cfg(windows)]

use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, SocketAddrV4, TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use rcgen::{
    BasicConstraints, CertificateParams, CrlDistributionPoint, CustomExtension, DnType,
    ExtendedKeyUsagePurpose, IsCa, Issuer, KeyPair, KeyUsagePurpose, date_time_ymd,
};
use rustls::crypto::ring;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::server::{ClientHello, ResolvesServerCert};
use rustls::sign::CertifiedKey;
use rustls::version::{TLS12, TLS13};
use rustls::{
    AlertDescription, CertificateError, Error, HandshakeKind, ProtocolVersion, ServerConfig,
    ServerConnection, StreamOwned, SupportedProtocolVersion,
};
use vk_core::config::Mode;
use vk_core::methods::{Method, strategies};
use vk_core::session::Probe;
use vk_windows::tls::{TlsClient, TlsStream, Versions};
use vk_windows::transport::connect;

const HOST: &str = "updates.discord.com";
const ALERT: [u8; 7] = [21, 3, 3, 0, 2, 2, 40];
const TIMEOUT: Duration = Duration::from_secs(5);

type Server = StreamOwned<ServerConnection, TcpStream>;

struct Authority {
    root: Vec<u8>,
    issuer: Issuer<'static, KeyPair>,
}

fn authority_params(name: &str) -> CertificateParams {
    let mut params = CertificateParams::default();
    params.distinguished_name.push(DnType::CommonName, name);
    params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    params.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
    params
}

impl Authority {
    fn new() -> Self {
        let (params, key) = (
            authority_params("VasleshKon test root"),
            KeyPair::generate().unwrap(),
        );
        let root = params.self_signed(&key).unwrap().der().to_vec();
        Self {
            root,
            issuer: Issuer::new(params, key),
        }
    }

    fn client(&self) -> TlsClient {
        TlsClient::with_only_root(&self.root).unwrap()
    }

    fn sign(&self, change: impl FnOnce(&mut CertificateParams)) -> Identity {
        sign(&self.issuer, HOST, change)
    }
}

/// A certificate chain and its key.
struct Identity {
    chain: Vec<CertificateDer<'static>>,
    key: KeyPair,
}

fn sign(
    issuer: &Issuer<'static, KeyPair>,
    name: &str,
    change: impl FnOnce(&mut CertificateParams),
) -> Identity {
    let mut params = CertificateParams::new(vec![name.into()]).unwrap();
    params.distinguished_name.push(DnType::CommonName, name);
    params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
    params.use_authority_key_identifier_extension = true;
    change(&mut params);
    let key = KeyPair::generate().unwrap();
    let chain = vec![params.signed_by(&key, issuer).unwrap().der().clone()];
    Identity { chain, key }
}

/// Presents a chain without checking that the key belongs to it.
#[derive(Debug)]
struct Present(Arc<CertifiedKey>);

impl ResolvesServerCert for Present {
    fn resolve(&self, _: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        Some(self.0.clone())
    }
}

#[expect(deprecated, reason = "see TlsClient")]
fn server_config(
    identity: Identity,
    versions: &[&'static SupportedProtocolVersion],
) -> Arc<ServerConfig> {
    let provider = Arc::new(ring::default_provider());
    let key = PrivateKeyDer::try_from(identity.key.serialize_der()).unwrap();
    let key = provider.key_provider.load_private_key(key).unwrap();
    let present = Present(Arc::new(CertifiedKey::new(identity.chain, key)));
    let builder = ServerConfig::builder_with_provider(provider);
    let config = builder.with_protocol_versions(versions).unwrap();
    Arc::new(
        config
            .with_no_client_auth()
            .with_cert_resolver(Arc::new(present)),
    )
}

/// Runs `handler` for each connection on its own thread.
fn serve(handler: impl Fn(TcpStream) + Send + Sync + 'static) -> SocketAddrV4 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let SocketAddr::V4(address) = listener.local_addr().unwrap() else {
        unreachable!()
    };
    let handler = Arc::new(handler);
    thread::spawn(move || {
        for socket in listener.incoming() {
            let (socket, handler) = (socket.unwrap(), handler.clone());
            thread::spawn(move || handler(socket));
        }
    });
    address
}

/// Answers each request with `reply`. Then `end` decides how the connection closes.
fn serve_tls(config: Arc<ServerConfig>, reply: &'static [u8], end: fn(Server)) -> SocketAddrV4 {
    serve(move |socket| {
        let mut stream = StreamOwned::new(ServerConnection::new(config.clone()).unwrap(), socket);
        let mut request = Vec::new();
        let mut buffer = [0; 1024];
        while !request.ends_with(b"\r\n\r\n") {
            match stream.read(&mut buffer) {
                Ok(count) if count > 0 => request.extend_from_slice(&buffer[..count]),
                _ => return,
            }
        }
        stream.write_all(reply).unwrap();
        end(stream);
    })
}

fn close_cleanly(mut stream: Server) {
    stream.conn.send_close_notify();
    stream.flush().unwrap();
    cut(stream);
}

/// Ends the TCP connection in order. Without the shutdown, Windows resets it when the urgent
/// byte of an OOB method is still unread, and the reply is lost.
fn cut(stream: Server) {
    stream.sock.shutdown(Shutdown::Write).unwrap();
}

fn handshake_with(
    client: &TlsClient,
    address: SocketAddrV4,
    host: &str,
    method: Method,
    versions: Versions,
) -> io::Result<TlsStream> {
    let socket = connect(address, TIMEOUT).unwrap();
    client.handshake(socket, host, method, versions, TIMEOUT)
}

fn handshake(client: &TlsClient, address: SocketAddrV4, host: &str) -> io::Result<TlsStream> {
    handshake_with(client, address, host, Method::Plain, Versions::Tls12And13)
}

/// The TLS reason inside an I/O error.
fn reason(result: io::Result<TlsStream>) -> Error {
    let error = result.map(|_| ()).expect_err("the handshake must fail");
    let inner = error.get_ref().and_then(|e| e.downcast_ref::<Error>());
    inner
        .unwrap_or_else(|| panic!("not a TLS error: {error:?}"))
        .clone()
}

fn rejected(error: CertificateError) -> Error {
    Error::InvalidCertificate(error)
}

const OK: &[u8] = b"HTTP/1.1 200 OK\r\n\r\n";

#[test]
fn a_valid_server_works_with_both_versions() {
    let ca = Authority::new();
    let client = ca.client();
    for (offered, versions, expected) in [
        (&TLS13, Versions::Tls12And13, ProtocolVersion::TLSv1_3),
        (&TLS13, Versions::Tls13, ProtocolVersion::TLSv1_3),
        (&TLS12, Versions::Tls12And13, ProtocolVersion::TLSv1_2),
        (&TLS12, Versions::Tls12, ProtocolVersion::TLSv1_2),
    ] {
        let config = server_config(ca.sign(|_| {}), &[offered]);
        let address = serve_tls(config, OK, close_cleanly);
        // The second connection must be verified again instead of resuming the first.
        for _ in 0..2 {
            let stream = handshake_with(&client, address, HOST, Method::Plain, versions);
            let mut stream = stream.unwrap();
            assert_eq!(stream.conn.protocol_version(), Some(expected));
            stream.write_all(b"GET / HTTP/1.1\r\n\r\n").unwrap();
            let mut reply = Vec::new();
            stream.read_to_end(&mut reply).unwrap();
            assert_eq!(reply, OK);
            assert_eq!(stream.conn.handshake_kind(), Some(HandshakeKind::Full));
        }
    }
}

#[test]
fn an_intermediate_sent_by_the_server_completes_the_chain() {
    let ca = Authority::new();
    let (params, key) = (
        authority_params("VasleshKon test intermediate"),
        KeyPair::generate().unwrap(),
    );
    let middle = params.signed_by(&key, &ca.issuer).unwrap().der().clone();
    let issuer = Issuer::new(params, key);
    for send_it in [true, false] {
        let mut identity = sign(&issuer, HOST, |_| {});
        if send_it {
            identity.chain.push(middle.clone());
        }
        let address = serve_tls(server_config(identity, &[&TLS13]), OK, close_cleanly);
        let result = handshake(&ca.client(), address, HOST);
        assert_eq!(result.is_ok(), send_it);
    }
}

#[test]
fn bad_certificates_are_refused_with_the_reason() {
    let ca = Authority::new();
    let client = ca.client();
    let refuse = |identity, host| {
        let address = serve_tls(server_config(identity, &[&TLS13]), OK, close_cleanly);
        reason(handshake(&client, address, host))
    };
    let wrong_name = refuse(ca.sign(|_| {}), "discord.com");
    assert_eq!(wrong_name, rejected(CertificateError::NotValidForName));
    let expired = ca.sign(|p| p.not_after = date_time_ymd(2020, 1, 1));
    assert_eq!(refuse(expired, HOST), rejected(CertificateError::Expired));
    let early = ca.sign(|p| p.not_before = date_time_ymd(4000, 1, 1));
    assert_eq!(refuse(early, HOST), rejected(CertificateError::Expired));
    let usage = vec![ExtendedKeyUsagePurpose::ClientAuth];
    let for_clients = ca.sign(|p| p.extended_key_usages = usage);
    assert_eq!(
        refuse(for_clients, HOST),
        rejected(CertificateError::InvalidPurpose)
    );
    // Without a usage list a certificate is good for every purpose.
    let unlimited = ca.sign(|p| p.extended_key_usages.clear());
    let address = serve_tls(server_config(unlimited, &[&TLS13]), OK, close_cleanly);
    handshake(&client, address, HOST).unwrap();
    // A root with the trusted name but another key: TRUST_E_CERT_SIGNATURE.
    let forged = refuse(Authority::new().sign(|_| {}), HOST);
    let expected = "Windows rejected the certificate (0x80096004)";
    assert_eq!(forged, Error::General(expected.into()));
}

#[test]
fn a_certificate_authority_is_not_a_server() {
    let ca = Authority::new();
    let result = |role| {
        // The name and the usage are right, so only the role differs.
        let config = server_config(ca.sign(|p| p.is_ca = role), &[&TLS13]);
        handshake(&ca.client(), serve_tls(config, OK, close_cleanly), HOST)
    };
    // TRUST_E_BASIC_CONSTRAINTS.
    let expected = "Windows rejected the certificate (0x80096019)";
    let refused = reason(result(IsCa::Ca(BasicConstraints::Unconstrained)));
    assert_eq!(refused, Error::General(expected.into()));
    result(IsCa::ExplicitNoCa).unwrap();
}

/// RFC 5280 section 4.2: a critical extension that is not understood must be refused.
#[test]
fn an_unknown_critical_extension_is_refused() {
    let ca = Authority::new();
    let result = |critical| {
        let oid = [1, 3, 6, 1, 4, 1, 99999, 1];
        let mut extension = CustomExtension::from_oid_content(&oid, vec![5, 0]);
        extension.set_criticality(critical);
        let identity = ca.sign(|p| p.custom_extensions = vec![extension]);
        let config = server_config(identity, &[&TLS13]);
        handshake(&ca.client(), serve_tls(config, OK, close_cleanly), HOST)
    };
    // CERT_E_CRITICAL.
    let expected = "Windows rejected the certificate (0x800B0105)";
    assert_eq!(reason(result(true)), Error::General(expected.into()));
    result(false).unwrap();
}

#[test]
fn a_wildcard_covers_exactly_one_label() {
    let ca = Authority::new();
    let identity = sign(&ca.issuer, "*.discord.com", |_| {});
    let address = serve_tls(server_config(identity, &[&TLS13]), OK, close_cleanly);
    let client = ca.client();
    handshake(&client, address, HOST).unwrap();
    for host in ["discord.com", "a.updates.discord.com", "updates.discord.gg"] {
        let refused = reason(handshake(&client, address, host));
        assert_eq!(
            refused,
            rejected(CertificateError::NotValidForName),
            "{host}"
        );
    }
}

#[test]
fn windows_trust_refuses_an_unknown_root() {
    let ca = Authority::new();
    let mut identity = ca.sign(|_| {});
    identity.chain.push(ca.root.clone().into());
    let address = serve_tls(server_config(identity, &[&TLS13]), OK, close_cleanly);
    let result = handshake(&TlsClient::new().unwrap(), address, HOST);
    assert_eq!(reason(result), rejected(CertificateError::UnknownIssuer));
    // The same server passes once its root is trusted.
    handshake(&ca.client(), address, HOST).unwrap();
}

#[test]
fn a_copied_certificate_is_useless_without_its_key() {
    let ca = Authority::new();
    for version in [&TLS12, &TLS13] {
        let mut identity = ca.sign(|_| {});
        identity.key = KeyPair::generate().unwrap();
        let address = serve_tls(server_config(identity, &[version]), OK, close_cleanly);
        let result = handshake(&ca.client(), address, HOST);
        assert_eq!(reason(result), rejected(CertificateError::BadSignature));
    }
}

#[test]
fn an_ip_address_needs_a_certificate_for_it() {
    let ca = Authority::new();
    // Resolvers are addressed by IP, so their ClientHello has no name to split.
    for (name, valid) in [("127.0.0.1", true), ("127.0.0.2", false), (HOST, false)] {
        let identity = sign(&ca.issuer, name, |_| {});
        let address = serve_tls(server_config(identity, &[&TLS13]), OK, close_cleanly);
        let result = handshake(&ca.client(), address, "127.0.0.1");
        assert_eq!(result.is_ok(), valid, "{name}");
    }
}

#[test]
fn revocation_servers_are_never_contacted() {
    let contacts = Arc::new(AtomicUsize::new(0));
    let counter = contacts.clone();
    let revocation = serve(move |_| {
        counter.fetch_add(1, Ordering::SeqCst);
    });
    let ca = Authority::new();
    let list = CrlDistributionPoint {
        uris: vec![format!("http://{revocation}/{}.crl", std::process::id())],
    };
    let mut identity = ca.sign(|p| p.crl_distribution_points = vec![list]);
    identity.chain.push(ca.root.clone().into());
    let address = serve_tls(server_config(identity, &[&TLS13]), OK, close_cleanly);
    let start = Instant::now();
    handshake(&ca.client(), address, HOST).unwrap();
    handshake(&TlsClient::new().unwrap(), address, HOST).unwrap_err();
    assert!(start.elapsed() < Duration::from_secs(2));
    assert_eq!(contacts.load(Ordering::SeqCst), 0);
}

#[test]
fn a_tls12_server_is_refused_by_a_tls13_client() {
    let ca = Authority::new();
    let config = server_config(ca.sign(|_| {}), &[&TLS12]);
    let address = serve_tls(config, OK, close_cleanly);
    let client = ca.client();
    let result = handshake_with(&client, address, HOST, Method::Plain, Versions::Tls13);
    let expected = Error::AlertReceived(AlertDescription::ProtocolVersion);
    assert_eq!(reason(result), expected);
    let probe = |versions| client.probe(HOST, address, Method::Plain, versions);
    assert_eq!(probe(Versions::Tls13), Probe::Blocked);
    assert!(matches!(probe(Versions::Tls12And13), Probe::Passed(_)));

    // And the other way round.
    let address = serve_tls(server_config(ca.sign(|_| {}), &[&TLS13]), OK, close_cleanly);
    let probe = client.probe(HOST, address, Method::Plain, Versions::Tls12);
    assert_eq!(probe, Probe::Blocked);
}

#[test]
fn alerts_silence_and_cuts_end_the_handshake() {
    let client = Authority::new().client();
    let alert = serve(|mut socket| {
        socket.write_all(&ALERT).unwrap();
        let _ = socket.read_to_end(&mut Vec::new());
    });
    let expected = Error::AlertReceived(AlertDescription::HandshakeFailure);
    assert_eq!(reason(handshake(&client, alert, HOST)), expected);

    let closing = serve(|mut socket| {
        // Reads the ClientHello first, so that the close is not a reset.
        let _ = socket.read(&mut [0; 4096]);
    });
    let error = handshake(&client, closing, HOST).map(|_| ()).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::UnexpectedEof);

    let silent = serve(|mut socket| {
        let _ = socket.read_to_end(&mut Vec::new());
    });
    let socket = connect(silent, TIMEOUT).unwrap();
    let limit = Duration::from_millis(300);
    let start = Instant::now();
    let versions = Versions::Tls12And13;
    let result = client.handshake(socket, HOST, Method::Plain, versions, limit);
    let kind = result.map(|_| ()).unwrap_err().kind();
    assert!(
        matches!(kind, io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock),
        "{kind:?}"
    );
    assert!((250..1500).contains(&start.elapsed().as_millis()));
}

#[test]
fn a_cut_connection_is_not_a_clean_end() {
    let ca = Authority::new();
    for version in [&TLS12, &TLS13] {
        for (end, clean) in [(close_cleanly as fn(Server), true), (cut, false)] {
            let config = server_config(ca.sign(|_| {}), &[version]);
            let address = serve_tls(config, OK, end);
            let mut stream = handshake(&ca.client(), address, HOST).unwrap();
            stream.write_all(b"GET / HTTP/1.1\r\n\r\n").unwrap();
            let mut reply = [0; 64];
            let count = stream.read(&mut reply).unwrap();
            assert_eq!(&reply[..count], OK);
            let end = stream.read(&mut reply).map_err(|e| e.kind());
            let expected = if clean {
                Ok(0)
            } else {
                Err(io::ErrorKind::UnexpectedEof)
            };
            assert_eq!(end, expected);
        }
    }
}

#[test]
fn every_method_completes_a_verified_probe() {
    let ca = Authority::new();
    let config = server_config(ca.sign(|_| {}), &[&TLS13, &TLS12]);
    let address = serve_tls(config, OK, close_cleanly);
    let client = ca.client();
    let manual = strategies().iter().map(|&mode| Method::Manual(mode));
    for method in manual.chain([Method::Plain, Method::Packed]) {
        for versions in [Versions::Tls13, Versions::Tls12And13] {
            let result = client.probe(HOST, address, method, versions);
            assert!(matches!(result, Probe::Passed(_)), "{method:?} {result:?}");
        }
    }
}

#[test]
fn the_first_flight_follows_the_method() {
    let (flights, seen) = mpsc::channel();
    let address = serve(move |mut socket| {
        socket
            .set_read_timeout(Some(Duration::from_millis(300)))
            .unwrap();
        let mut flight = Vec::new();
        let _ = socket.read_to_end(&mut flight);
        flights.send(flight).unwrap();
    });
    let client = Authority::new().client();
    let records = |method, host| {
        let _ = handshake_with(&client, address, host, method, Versions::Tls13);
        let flight = seen.recv_timeout(TIMEOUT).unwrap();
        let (mut rest, mut count) = (&flight[..], 0);
        while let [22, 3, _, a, b, tail @ ..] = rest {
            rest = &tail[usize::from(u16::from_be_bytes([*a, *b]))..];
            count += 1;
        }
        assert!(rest.is_empty());
        count
    };
    assert_eq!(records(Method::Plain, HOST), 1);
    assert_eq!(records(Method::Packed, HOST), 2);
    assert_eq!(records(Method::Manual(Mode::TlsRec), HOST), 2);
    assert!(records(Method::Manual(Mode::Multi), HOST) > 4);
    // Nothing to split without a name.
    assert_eq!(records(Method::Packed, "127.0.0.1"), 1);
}

#[test]
fn only_a_verified_http_reply_passes_a_probe() {
    let ca = Authority::new();
    let client = ca.client();
    let probe = |address| client.probe(HOST, address, Method::Plain, Versions::Tls12And13);
    let server = |reply, end| {
        let config = server_config(ca.sign(|_| {}), &[&TLS13]);
        serve_tls(config, reply, end)
    };
    assert!(matches!(probe(server(OK, close_cleanly)), Probe::Passed(_)));
    // The first bytes decide, however the connection ends.
    assert!(matches!(probe(server(b"H", cut)), Probe::Passed(_)));
    assert_eq!(probe(server(b"NOPE", close_cleanly)), Probe::Blocked);
    assert_eq!(probe(server(b"", close_cleanly)), Probe::Blocked);
    assert_eq!(probe(server(b"", cut)), Probe::Blocked);

    let stranger = server_config(Authority::new().sign(|_| {}), &[&TLS13]);
    assert_eq!(
        probe(serve_tls(stranger, OK, close_cleanly)),
        Probe::Blocked
    );

    // Nothing listens here.
    let closed = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = closed.local_addr().unwrap().port();
    drop(closed);
    let closed = SocketAddrV4::new(Ipv4Addr::LOCALHOST, port);
    assert_eq!(probe(closed), Probe::NoConnect);

    let silent = serve(|mut socket| {
        let _ = socket.read_to_end(&mut Vec::new());
    });
    let start = Instant::now();
    assert_eq!(probe(silent), Probe::Blocked);
    assert!((3400..5000).contains(&start.elapsed().as_millis()));
}
