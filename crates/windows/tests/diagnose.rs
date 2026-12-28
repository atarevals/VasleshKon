//! Runs the whole connection test against loopback servers. Nothing leaves this computer.
#![cfg(windows)]

use std::fs;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpListener, UdpSocket};
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;

use rcgen::{
    BasicConstraints, CertificateParams, ExtendedKeyUsagePurpose, IsCa, Issuer, KeyPair,
    KeyUsagePurpose,
};
use rustls::crypto::ring;
use rustls::pki_types::PrivateKeyDer;
use rustls::{ServerConfig, ServerConnection, StreamOwned};
use vk_core::config::Dns;
use vk_core::resolver::{Endpoint, RESOLVERS, Resolver};
use vk_core::services::Service;
use vk_core::status::{Facts, Listener, ProxyService};
use vk_windows::diagnose::{Reach, run, setup, update_tls};
use vk_windows::lookup::Resolvers;
use vk_windows::tls::TlsClient;

/// Public, so that the DNS rules accept it. Connections to it go to the loopback server.
const SERVER: [u8; 4] = [162, 159, 128, 233];
const EXE: &str = r"C:\Program Files\VasleshKon\VasleshKon-service.exe";

fn local(address: SocketAddr) -> SocketAddrV4 {
    let SocketAddr::V4(address) = address else {
        unreachable!()
    };
    address
}

/// A test root, and a server configuration whose certificate names every host in use.
fn certificates() -> (Vec<u8>, Arc<ServerConfig>) {
    let mut params = CertificateParams::default();
    params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    params.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
    let key = KeyPair::generate().unwrap();
    let root = params.self_signed(&key).unwrap().der().to_vec();
    let issuer = Issuer::new(params, key);

    let names = [
        "discord.com",
        "updates.discord.com",
        "stable.dl2.discordapp.net",
        "gateway.discord.gg",
        "discord-attachments-uploads-prd.storage.googleapis.com",
        "cdn.discordapp.com",
        "media.discordapp.net",
        "1.1.1.1",
    ];
    let mut params = CertificateParams::new(names.map(String::from).to_vec()).unwrap();
    params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
    params.use_authority_key_identifier_extension = true;
    let key = KeyPair::generate().unwrap();
    let chain = vec![params.signed_by(&key, &issuer).unwrap().der().clone()];
    let key = PrivateKeyDer::try_from(key.serialize_der()).unwrap();
    #[expect(deprecated, reason = "see TlsClient")]
    let provider = Arc::new(ring::default_provider());
    let builder = ServerConfig::builder_with_provider(provider);
    let builder = builder.with_safe_default_protocol_versions().unwrap();
    let config = builder.with_no_client_auth().with_single_cert(chain, key);
    (root, Arc::new(config.unwrap()))
}

/// The reply to one request head.
fn respond(head: &str, manifest_url: &str) -> Vec<u8> {
    let body = if head.starts_with("GET /cdn-cgi/trace") {
        "fl=1\nip=203.0.113.7\n".to_owned()
    } else if head.starts_with("GET /distributions/") {
        format!(r#"{{"full":{{"host_version":[1,0,9000],"url":"{manifest_url}"}}}}"#)
    } else {
        String::new()
    };
    format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .into_bytes()
}

fn read_head(stream: &mut impl Read) -> Option<String> {
    let mut head = Vec::new();
    let mut byte = [0];
    while !head.ends_with(b"\r\n\r\n") {
        if !matches!(stream.read(&mut byte), Ok(1)) {
            return None;
        }
        head.push(byte[0]);
    }
    String::from_utf8(head).ok()
}

/// Stands for every HTTPS server, and for the local proxy.
fn https_server(config: Arc<ServerConfig>, restricted: bool) -> SocketAddrV4 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = local(listener.local_addr().unwrap());
    thread::spawn(move || {
        for socket in listener.incoming() {
            let connection = ServerConnection::new(config.clone()).unwrap();
            thread::spawn(move || {
                let mut stream = StreamOwned::new(connection, socket.unwrap());
                if let Some(head) = read_head(&mut stream) {
                    let reply = if head.starts_with("GET /attachments/connectivity-check ") {
                        let details = if restricted {
                            "This service is not available in your location"
                        } else {
                            "Access denied"
                        };
                        let body = format!(
                            "<Error><Code>AccessDenied</Code><Details>{details}</Details></Error>"
                        );
                        format!(
                            "HTTP/1.1 403 Forbidden\r\nContent-Length: {}\r\n\r\n{body}",
                            body.len()
                        )
                        .into_bytes()
                    } else {
                        respond(&head, "https://dl2.discordapp.net/x")
                    };
                    let _ = stream.write_all(&reply);
                    stream.conn.send_close_notify();
                    let _ = stream.flush();
                }
            });
        }
    });
    address
}

fn bridge_server() -> SocketAddrV4 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = local(listener.local_addr().unwrap());
    thread::spawn(move || {
        for socket in listener.incoming() {
            let mut socket = socket.unwrap();
            if let Some(head) = read_head(&mut socket) {
                let url = "http://127.0.0.1:44380/_dl/dl2.discordapp.net/x";
                let _ = socket.write_all(&respond(&head, url));
            }
        }
    });
    address
}

/// A DNS server: the same public address for every name, and fixed TXT records.
fn dns_server() -> SocketAddrV4 {
    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    let address = local(socket.local_addr().unwrap());
    thread::spawn(move || {
        let mut buffer = [0; 512];
        while let Ok((length, from)) = socket.recv_from(&mut buffer) {
            let mut reply = buffer[..length].to_vec();
            let text = reply[length - 3] == 16;
            reply[2] = 0x81;
            reply[3] = 0x80;
            reply[7] = 1;
            if text {
                let record = if reply[12..].starts_with(&[7]) {
                    "64500 | US | arin | 2010-01-01 | EXAMPLE-NET, US"
                } else {
                    "64500 | 203.0.113.0/24 | US"
                };
                let size = record.len() as u8;
                reply.extend([0xc0, 0x0c, 0, 16, 0, 1, 0, 0, 0, 60, 0, size + 1, size]);
                reply.extend(record.bytes());
            } else {
                reply.extend([0xc0, 0x0c, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4]);
                reply.extend(SERVER);
            }
            socket.send_to(&reply, from).unwrap();
        }
    });
    address
}

fn facts() -> Facts {
    Facts {
        expected_exe: EXE.into(),
        service: Ok(Some(ProxyService {
            path: format!("\"{EXE}\""),
            account: r"NT AUTHORITY\LocalService".into(),
            auto_start: true,
            demand_start: false,
            running: true,
            pid: 100,
        })),
        exe_present: Ok(true),
        config: Ok(Some("mode=auto\r\nservices=Discord\r\n".into())),
        hosts: Ok(String::new()),
        dns_rules: Ok(Vec::new()),
        adapters: Ok(Vec::new()),
        listeners: Ok(["127.0.0.1:443", "127.0.0.1:44380"]
            .map(|address| Listener {
                address: address.parse().unwrap(),
                pid: 100,
            })
            .to_vec()),
        processes: Ok(Vec::new()),
        windows_services: Ok(Vec::new()),
        running_drivers: Ok(Vec::new()),
        legacy_task: Ok(None),
        learned_method: Ok(None),
        setup_journal: Ok(None),
    }
}

/// A folder next to the test program, because the system folder may be on another drive.
fn folder(name: &str) -> PathBuf {
    let program = std::env::current_exe().unwrap();
    let folder = program.with_file_name(format!("diagnose-{name}"));
    fs::create_dir_all(&folder).unwrap();
    let _ = fs::remove_file(folder.join("VasleshKon-strategy.txt"));
    folder
}

fn reach(name: &str, facts: fn() -> Facts) -> Reach {
    let (root, config) = certificates();
    let https = https_server(config, name == "restricted");
    let bridge = bridge_server();
    let dns = dns_server();
    let tls = TlsClient::with_only_root(&root).unwrap();
    let table = RESOLVERS
        .iter()
        .map(|real| Resolver {
            endpoint: Endpoint::UnencryptedUdp(dns),
            ..*real
        })
        .collect();
    let data = folder(name);
    Reach {
        resolvers: Resolvers::with_table(tls.clone(), table),
        tls,
        dns: Dns::Auto,
        note: data.join("VasleshKon-setup.txt"),
        data,
        facts: Box::new(facts),
        system_resolve: Box::new(|_| vec![Ipv4Addr::LOCALHOST]),
        route: Box::new(move |address| {
            if address.port() == 44380 {
                bridge
            } else {
                https
            }
        }),
    }
}

#[test]
fn an_explicit_location_denial_fails_the_discord_upload_check() {
    let reach = reach("restricted", facts);
    let mut lines = Vec::new();
    let code = run(&reach, setup(vec![Service::Discord]), |line| {
        lines.push(line.to_owned());
        true
    });
    assert_eq!(code, Some(6));
    assert!(
        lines
            .iter()
            .any(|line| line.contains("unavailable in your location"))
    );
}

#[test]
fn a_healthy_computer_passes_and_saves_a_method() {
    let reach = reach("healthy", facts);
    let mut lines = Vec::new();
    let code = run(&reach, setup(vec![Service::Discord]), |line| {
        lines.push(line.to_owned());
        true
    });
    let report = lines.join("\n");
    assert_eq!(code, Some(0), "{report}");
    for expected in [
        "[i] Provider: EXAMPLE-NET, US (AS64500)",
        "[+] Discord · updates.discord.com: working · ",
        "[+] Discord HTTPS tests passed. Method: ",
        "[i] Discord attachment server responded",
        "[i] TLS 1.2 HEAD · direct test (",
        "[i] TLS 1.3 HEAD · direct test (",
        "[+] Received the Discord update manifest through the local TLS 1.3 bridge (",
        "[+] Received the Discord update manifest through the local proxy (",
        "[+] Windows service running.",
    ] {
        assert!(report.contains(expected), "{expected}\n{report}");
    }
    assert!(!report.contains("local proxy: failed"), "{report}");
    let saved = fs::read_to_string(reach.data.join("VasleshKon-strategy.txt")).unwrap();
    let method = report.split("tests passed. Method: ").nth(1).unwrap();
    assert_eq!(saved, format!("v9:{}", method.lines().next().unwrap()));
}

#[test]
fn cancelling_stops_the_test_before_it_saves() {
    let reach = reach("cancelled", facts);
    let mut lines = 0;
    let code = run(&reach, setup(vec![Service::Discord]), |line| {
        lines += 1;
        !line.starts_with("# Methods")
    });
    assert_eq!(code, None);
    assert!(lines > 10);
    assert!(!reach.data.join("VasleshKon-strategy.txt").exists());
}

#[test]
fn a_stopped_proxy_fails_the_update_check() {
    let reach = reach("stopped", || Facts {
        service: Ok(None),
        listeners: Ok(Vec::new()),
        ..facts()
    });
    let mut lines = Vec::new();
    let code = run(&reach, setup(vec![Service::Discord]), |line| {
        lines.push(line.to_owned());
        true
    });
    assert_eq!(code, Some(6));
    let report = lines.join("\n");
    assert!(
        report.contains("[!] The VasleshKon proxy is stopped."),
        "{report}"
    );
    assert!(
        report.contains("[i] Windows service not installed."),
        "{report}"
    );
}

#[test]
fn update_tls_compares_both_versions() {
    let reach = reach("update-tls", facts);
    let rows = update_tls(&reach);
    assert_eq!(rows.len(), 2);
    for (row, version) in rows.iter().zip(["TLS 1.2", "TLS 1.3"]) {
        let start = format!("{version} HEAD · direct test (splitsni, address 1): working · ");
        assert!(row.starts_with(&start), "{row}");
        assert!(row.contains(" · local proxy: working · "), "{row}");
    }
}
