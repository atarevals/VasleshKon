//! Each asserted line quotes the original that prints it, with its line number:
//! `proxy:` is VasleshKon-proxy.cs and `ps1:` is VasleshKon.ps1.

use std::net::Ipv4Addr;

use vk_core::config::Mode;
use vk_core::diagnose::*;
use vk_core::methods::{Method, MethodState, strategies};
use vk_core::services::Service;
use vk_core::session::Probe;
use vk_core::status::{Facts, Listener, Process, ProxyService, Unreadable};

#[test]
fn a_media_server_without_a_reply_is_named() {
    let log = "\
[t] (socket_client.cpp:71): TryConnect: 104.29.0.1:19318 with ssrc: 1
[t] (udp_socket.cpp:116): TryConnect: 104.29.0.1:19318 with ssrc: 1
[t] (udp_socket.cpp:116): TryConnect: 104.29.0.2:19335 with ssrc: 2
[t] (udp_socket.cpp:443): ConnectionAttemptFinished: succeeded, local address: 192.0.2.1:5
[t] (udp_socket.cpp:443): ConnectionAttemptFinished: failed with error: timed out
[t] (udp_socket.cpp:443): ConnectionAttemptFinished: failed with error: nobody asked
";
    assert_eq!(
        vk_core::diagnose::media_report(log),
        [
            "[+] Discord media server 104.29.0.2:19335: 1 connected, 0 without a reply",
            "[!] Discord media server 104.29.0.1:19318: 0 connected, 1 without a reply",
            "[!] Discord chose a voice or live server that does not answer on this connection. In Discord, change Edit Channel > Region Override and try again.",
        ]
    );
    let recovered = format!(
        "{log}[t] (udp_socket.cpp:116): TryConnect: 104.29.0.1:19318 with ssrc: 3
[t] (udp_socket.cpp:443): ConnectionAttemptFinished: succeeded, local address: 192.0.2.1:5
"
    );
    assert_eq!(vk_core::diagnose::media_report(&recovered).len(), 2);
}

#[test]
fn voice_timeouts_are_not_latency_samples() {
    let stats=voice_report("Sending ping to example, seq: 1\nPing timeout from: example, seq: 1\nPing received from example, seq: 2, rtt: 61\nPing received from example, seq: 3, rtt: 72\nPing received from example, seq: 4, rtt: 64\n").unwrap();
    assert!(stats.contains("3 replies"));
    assert!(stats.contains("1 timeouts"));
    assert!(stats.contains("61/64/72 ms"));
    assert!(!stats.contains("example"));
    assert!(
        voice_report("Ping timeout from: example, seq: 1")
            .unwrap()
            .contains("no RTT")
    );
    assert!(voice_report("Transport stats for user: 1, rtt: 5000").is_none());
}

#[test]
fn media_check_rejects_error_pages_and_incomplete_images() {
    let png = b"\x89PNG\r\n\x1a\n...\0\0\0\0IEND\xaeB`\x82";
    assert!(avatar_ok(200, png));
    assert!(!avatar_ok(200, &png[..10]));
    assert!(!avatar_ok(200, b"access denied"));
    assert!(!avatar_ok(401, png));
}

const SERVER: Ipv4Addr = Ipv4Addr::new(162, 159, 128, 233);
const SECOND: Ipv4Addr = Ipv4Addr::new(162, 159, 135, 232);

#[test]
fn the_attachment_route_needs_positive_evidence_at_both_ends() {
    let blocked = (
        403,
        b"<Error><Details>This service is not available in your location</Details></Error>"
            .to_vec(),
    );
    let normal = (403, b"<Error><Code>AccessDenied</Code><Details>Anonymous caller does not have storage.objects.get access</Details></Error>".to_vec());
    assert!(attachment_restricted(&blocked));
    assert!(!attachment_restricted(&normal));
    assert!(attachment_route_usable(&normal));
    assert!(!attachment_route_usable(&blocked));
    assert!(!attachment_route_usable(&(403, b"Access denied".to_vec())));
    assert!(!attachment_route_usable(&(200, b"login".to_vec())));
    assert!(!attachment_route_usable(&(500, normal.1)));
}

type Probes = Box<dyn Fn(&str, Ipv4Addr, Method, Tls) -> Probe>;

/// The computer and network one test run sees.
struct World {
    resolvers: Vec<Option<u32>>,
    trace: Option<&'static str>,
    addresses: fn(&str) -> Option<Vec<Ipv4Addr>>,
    probe: Probes,
    proxy: ProxyState,
    bridge: bool,
    bridge_reply: Reply,
    system_reply: Reply,
    install: Option<InstallState>,
}

fn manifest(url: &str) -> Reply {
    Reply::Response {
        status: 200,
        host_version: Some("1.0.9000".to_owned()),
        url: Some(url.to_owned()),
    }
}

impl World {
    fn healthy() -> Self {
        Self {
            resolvers: vec![Some(23); 9],
            trace: Some("fl=1\nip=203.0.113.7\nts=2\n"),
            addresses: |_| Some(vec![SERVER]),
            // Every method works, split2 fastest.
            probe: Box::new(|_, _, method, _| {
                Probe::Passed(if method.name() == "split2" { 40 } else { 90 })
            }),
            proxy: ProxyState::Ready,
            bridge: true,
            bridge_reply: manifest("http://127.0.0.1:44380/_dl/dl2.discordapp.net/x"),
            system_reply: manifest("https://dl2.discordapp.net/x"),
            install: Some(InstallState {
                service: ServiceState::Running,
                blocker: None,
                conflicts: Vec::new(),
                note: None,
            }),
        }
    }

    fn answer(&self, action: &Action) -> Event {
        match action {
            Action::Print(_) | Action::PreferResolver(_) | Action::Save(_) => Event::Next,
            Action::QueryResolvers { .. } => Event::Resolvers(self.resolvers.clone()),
            Action::Trace { .. } => Event::Trace(self.trace.map(str::to_owned)),
            Action::QueryTxt { name } => Event::Txt(Some(vec![if name.starts_with("AS") {
                "64500 | US | arin | 2010-01-01 | EXAMPLE-NET, US".to_owned()
            } else {
                "64500 64501 | 203.0.113.0/24 | US | arin |".to_owned()
            }])),
            Action::Resolve { host } => Event::Resolved((self.addresses)(host)),
            Action::Probe {
                host,
                address,
                method,
                tls,
            } => Event::Probed((self.probe)(host, *address, *method, *tls)),
            Action::ProbeAll { host, address, tls } => Event::ProbedAll(
                strategies()
                    .iter()
                    .map(|&mode| {
                        let method = Method::Manual(mode);
                        (mode, (self.probe)(host, *address, method, *tls))
                    })
                    .collect(),
            ),
            Action::CheckProxy => Event::Proxy(self.proxy),
            Action::CheckBridge => Event::Bridge(self.bridge),
            Action::Request { url } if url.starts_with("http://127.0.0.1") => {
                Event::Reply(self.bridge_reply.clone())
            }
            Action::Request { .. } => Event::Reply(self.system_reply.clone()),
            Action::ReadInstallState => Event::Install(self.install.clone()),
            Action::Done(_) => unreachable!("the run is over"),
        }
    }

    /// Runs at most `steps` actions.
    fn run(&self, services: &[Service], methods: &mut MethodState, steps: usize) -> Vec<Action> {
        let mut test = Diagnose::new(Setup {
            services: services.to_vec(),
            system_tls13: true,
            phoenix: true,
            x64: true,
            script_checks: true,
        });
        self.drive(&mut test, methods, steps)
    }

    fn drive(&self, test: &mut Diagnose, methods: &mut MethodState, steps: usize) -> Vec<Action> {
        let mut actions = Vec::new();
        let mut event = Event::Start;
        while actions.len() < steps {
            let action = test.next(event, methods);
            actions.push(action.clone());
            if matches!(action, Action::Done(_)) {
                break;
            }
            event = self.answer(&action);
            assert!(actions.len() < 2000, "the test does not end");
        }
        actions
    }
}

struct Outcome {
    lines: Vec<String>,
    saved: Vec<Mode>,
    code: u8,
    actions: Vec<Action>,
}

fn outcome(actions: Vec<Action>) -> Outcome {
    let lines = actions
        .iter()
        .filter_map(|action| match action {
            Action::Print(line) => Some(line.clone()),
            _ => None,
        })
        .collect();
    let saved = actions
        .iter()
        .filter_map(|action| match action {
            Action::Save(method) => Some(*method),
            _ => None,
        })
        .collect();
    let Some(&Action::Done(code)) = actions.last() else {
        panic!("not finished");
    };
    Outcome {
        lines,
        saved,
        code,
        actions,
    }
}

fn run(world: &World, services: &[Service]) -> Outcome {
    outcome(world.run(services, &mut MethodState::default(), usize::MAX))
}

/// The lines from the one equal to `first`, as many as `expected`.
fn assert_block(outcome: &Outcome, expected: &[&str]) {
    let start = outcome.lines.iter().position(|line| line == expected[0]);
    let start = start.unwrap_or_else(|| panic!("{:?} not in {:#?}", expected[0], outcome.lines));
    let end = outcome.lines.len().min(start + expected.len());
    assert_eq!(outcome.lines[start..end], *expected);
}

#[test]
fn a_healthy_discord_run_prints_the_original_report() {
    let done = run(&World::healthy(), &[Service::Discord]);
    let mut expected = vec![
        "# Internet and DNS",                                            // proxy:2218
        "[+] Cloudflare 1.1.1.1: 23 ms",                                 // proxy:2238
        "[+] Cloudflare 1.0.0.1: 23 ms",                                 // proxy:2238
        "[+] Cloudflare 162.159.36.1: 23 ms",                            // proxy:2238
        "[+] Cloudflare 162.159.46.1: 23 ms",                            // proxy:2238
        "[+] Google 8.8.8.8: 23 ms",                                     // proxy:2238
        "[+] Google 8.8.4.4: 23 ms",                                     // proxy:2238
        "[+] AdGuard 94.140.14.140: 23 ms",                              // proxy:2238
        "[+] Quad9 9.9.9.10 (port 9953): 23 ms",                         // proxy:2238
        "[+] Quad9 149.112.112.10 (port 9953): 23 ms",                   // proxy:2238
        "[i] Provider: EXAMPLE-NET, US (AS64500)",                       // proxy:2242, 2103
        "# Discord connection check",                                    // proxy:2136
        "# Access check",                                                // proxy:2140
        "[i] Windows test protocols: TLS 1.2 / 1.3",                     // proxy:2141
        "[i] discord.com appears unrestricted on this network (90 ms).", // proxy:2144
        "# Methods",                                                     // proxy:2147
    ];
    // proxy:2168 `(ms[i] >= 0 ? "[+] " : "[i] ") + Strategies[i] + ": " + ResultText(ms[i])`
    let methods: Vec<String> = strategies()
        .iter()
        .map(|mode| {
            let ms = if *mode == Mode::Split2 { 40 } else { 90 };
            format!("[+] {}: working · {ms} ms", mode.name())
        })
        .collect();
    expected.extend(methods.iter().map(String::as_str));
    expected.extend([
        "# HTTPS connectivity tests (split2)",        // proxy:2176
        "[+] Discord · discord.com: working · 40 ms", // proxy:2198
        "[+] Discord · updates.discord.com: working · 40 ms",
        "[+] Discord · stable.dl2.discordapp.net: working · 40 ms",
        "[+] Discord · gateway.discord.gg: working · 40 ms",
        "[+] Discord · cdn.discordapp.com: working · 40 ms",
        "[+] Discord · media.discordapp.net: working · 40 ms",
        "[+] Discord HTTPS tests passed. Method: split2", // proxy:2203
        "# Results",                                      // proxy:2253
        "[i] Times in ms include TCP, TLS and the HTTPS response. Game and voice chat latency \
         are measured separately.", // proxy:2254
        "[+] All selected services passed the HTTPS tests.", // proxy:2256
        "[i] This test cannot confirm whether Discord starts or updates. Check the log for \
         live connection errors.", // proxy:2259
        "# Discord desktop update",                       // ps1:851
        // ps1:867 and proxy:2121
        "[i] TLS 1.2 HEAD · direct test (split2, address 1): working · 40 ms · local proxy: \
         working · 90 ms",
        "[i] TLS 1.3 HEAD · direct test (split2, address 1): working · 40 ms · local proxy: \
         working · 90 ms",
        // ps1:872
        "[i] Requesting update manifest · local TLS 1.3 bridge (127.0.0.1:44380)",
        // ps1:886
        "[+] Received the Discord update manifest through the local TLS 1.3 bridge \
         (phoenix, x64).",
        "[i] Requesting update manifest · Windows HTTP · system TLS settings", // ps1:895
        // ps1:909
        "[+] Received the Discord update manifest through the local proxy (phoenix, x64).",
        "# Installation status",        // ps1:834
        "[+] Windows service running.", // ps1:838
    ]);
    assert_eq!(done.lines, expected);
    assert_eq!(done.saved, [Mode::Split2]);
    assert_eq!(done.code, 0);

    let urls: Vec<_> = done
        .actions
        .iter()
        .filter_map(|action| match action {
            Action::Request { url } => Some(url.as_str()),
            _ => None,
        })
        .collect();
    // ps1:873 and ps1:896
    assert_eq!(
        urls,
        [
            "http://127.0.0.1:44380/distributions/phoenix/manifests/latest?install_id=0&channel=stable&platform=win&arch=x64",
            "https://updates.discord.com/distributions/phoenix/manifests/latest?install_id=0&channel=stable&platform=win&arch=x64",
        ]
    );
}

#[test]
fn offline_saves_nothing_and_ends_with_6() {
    let mut world = World::healthy();
    world.resolvers = vec![None; 9];
    world.addresses = |_| None;
    world.proxy = ProxyState::Stopped;
    let done = run(&world, &[]);
    assert_block(
        &done,
        &[
            "[i] Cloudflare 1.1.1.1: no response", // proxy:2238
        ],
    );
    assert_block(
        &done,
        &[
            "[i] Provider: unknown",      // proxy:2242
            "# Discord connection check", // proxy:2136
            // proxy:2138
            "[!] discord.com could not be resolved. Check your internet connection.",
            "# Roblox connection check",
            "[!] www.roblox.com could not be resolved. Check your internet connection.",
            "# Results",
        ],
    );
    assert_block(
        &done,
        &[
            // proxy:2257
            "[!] 2 service checks failed. Share the report to help us investigate.",
        ],
    );
    assert_block(
        &done,
        &[
            "# Discord desktop update",
            // ps1:854
            "[!] The VasleshKon proxy is stopped. Click Install or Start on the Status page.",
            "# Installation status",
        ],
    );
    assert!(done.saved.is_empty());
    assert_eq!(done.code, 6);
}

#[test]
fn the_first_fully_passing_service_decides_the_saved_method() {
    let mut world = World::healthy();
    // Discord's update host is blocked, the rest works.
    world.probe = Box::new(|host, _, method, _| match host {
        "stable.dl2.discordapp.net" => Probe::Blocked,
        _ if method.name() == "tlsrec" && host.ends_with("roblox.com") => Probe::Passed(10),
        _ => Probe::Passed(if method.name() == "split2" { 40 } else { 90 }),
    });
    let done = run(&world, &[Service::Discord, Service::Roblox]);
    assert_block(&done, &["[!] Discord · stable.dl2.discordapp.net: failed"]); // proxy:2198
    assert_block(&done, &["[!] Discord · 1 addresses unreachable."]); // proxy:2205
    assert_block(&done, &["[+] Roblox HTTPS tests passed. Method: tlsrec"]); // proxy:2203
    assert_eq!(done.saved, [Mode::TlsRec]); // proxy:2255
    assert_eq!(done.code, 6);

    // The first pass stands when a later service fails.
    world.probe = Box::new(|host, _, _, _| match host {
        "auth.roblox.com" => Probe::NoConnect,
        _ => Probe::Passed(50),
    });
    let done = run(&world, &[Service::Roblox, Service::Discord]);
    assert_block(&done, &["[!] Roblox · auth.roblox.com: server unreachable"]); // proxy:2071
    assert_eq!(done.saved, [Mode::SplitSni]);
    assert_eq!(done.code, 6);
}

#[test]
fn each_service_alone_has_its_own_notes() {
    let wattpad = run(&World::healthy(), &[Service::Wattpad]);
    assert_block(&wattpad, &["# Wattpad connection check"]);
    assert_block(
        &wattpad,
        &[
            "[+] All selected services passed the HTTPS tests.",
            // proxy:2258
            "[i] The Wattpad test checks the HTTP response. Check sign-in and content separately.",
            "# Installation status",
        ],
    );
    assert!(wattpad.actions.iter().all(|a| *a != Action::CheckProxy));

    let roblox = run(&World::healthy(), &[Service::Roblox]);
    assert_block(&roblox, &["# Roblox connection check"]);
    assert!(
        !roblox
            .lines
            .iter()
            .any(|line| line.contains("Discord") || line.contains("Wattpad"))
    );
    assert_eq!((wattpad.code, roblox.code), (0, 0));
}

#[test]
fn a_missing_manifest_turns_0_into_6() {
    let mut world = World::healthy();
    world.bridge = false;
    world.system_reply = Reply::Failed("Timeout".to_owned());
    let done = run(&world, &[Service::Discord]);
    // ps1:920
    assert_block(
        &done,
        &["[!] Discord update request failed (phoenix, x64) · Timeout"],
    );
    assert_eq!(done.code, 6);
    assert_eq!(done.saved, [Mode::Split2]);

    for (reply, line) in [
        (
            Reply::Response {
                status: 403,
                host_version: None,
                url: None,
            },
            // ps1:916
            "[!] Discord update request failed (phoenix, x64) · HTTP 403",
        ),
        // ps1:912
        (
            manifest("http://dl2.discordapp.net/x"),
            "[!] Discord returned an invalid update manifest (phoenix, x64).",
        ),
        // ps1:922
        (
            Reply::Unreadable,
            "[!] Could not read the Discord update response.",
        ),
    ] {
        world.system_reply = reply;
        let done = run(&world, &[Service::Discord]);
        assert_block(&done, &[line]);
        assert_eq!(done.code, 6, "{line}");
    }
}

#[test]
fn a_working_bridge_covers_a_failed_system_request() {
    let mut world = World::healthy();
    world.system_reply = Reply::Failed("SecureChannelFailure".to_owned());
    let done = run(&world, &[Service::Discord]);
    // ps1:919
    assert_block(
        &done,
        &[
            "[i] System HTTPS update request failed (SecureChannelFailure). The local TLS 1.3 \
             bridge is working.",
        ],
    );
    assert_eq!(done.code, 0);

    world.system_reply = Reply::Unreadable;
    let done = run(&world, &[Service::Discord]);
    assert!(
        !done
            .lines
            .iter()
            .any(|line| line.contains("Could not read"))
    );
    assert_eq!(done.code, 0);

    // A bridge that answers badly covers nothing.
    world.bridge_reply = manifest("https://dl2.discordapp.net/x");
    let done = run(&world, &[Service::Discord]);
    // ps1:889
    assert_block(
        &done,
        &["[!] The local TLS 1.3 bridge returned an invalid update manifest (phoenix, x64)."],
    );
    assert_eq!(done.code, 6);
    world.bridge_reply = Reply::Failed("The operation has timed out.".to_owned());
    let done = run(&world, &[Service::Discord]);
    // ps1:892
    assert_block(
        &done,
        &[
            "[!] Local TLS 1.3 bridge request failed (phoenix, x64) · The operation has timed \
             out.",
        ],
    );
}

#[test]
fn proxy_problems_fail_the_update_check() {
    let mut world = World::healthy();
    for (state, line) in [
        (
            ProxyState::NotListening,
            // ps1:859
            "[!] VasleshKon is running but not listening on local port 443. Check the log for \
             startup errors.",
        ),
        (
            ProxyState::NotRouted,
            // ps1:863
            "[!] The Discord update address does not point to VasleshKon. Select Discord on the \
             Status page and click Repair.",
        ),
        // ps1:932
        (
            ProxyState::Unknown,
            "[!] Could not check the Discord update address.",
        ),
    ] {
        world.proxy = state;
        let done = run(&world, &[Service::Discord]);
        assert_block(
            &done,
            &["# Discord desktop update", line, "# Installation status"],
        );
        assert_eq!(done.code, 6, "{line}");
    }
}

#[test]
fn installation_status_reports_what_it_was_told() {
    let mut world = World::healthy();
    world.install = Some(InstallState {
        service: ServiceState::NeedsRepair {
            state: "Stopped".to_owned(),
            startup: "Disabled".to_owned(),
        },
        blocker: Some("nginx (PID 4)".to_owned()),
        conflicts: ["GoodbyeDPI", "Zapret", "GoodbyeDPI"]
            .map(str::to_owned)
            .to_vec(),
        note: Some("2026-01-01 00:00 · Port 443 is busy\r\n".to_owned()),
    });
    let done = run(&world, &[Service::Roblox]);
    assert_block(
        &done,
        &[
            "# Installation status",
            // ps1:837
            "[i] Windows service needs repair (state: Stopped, startup: Disabled).",
            "[i] Port 443 is in use by: nginx (PID 4)", // ps1:841
            "[i] Conflicting app: GoodbyeDPI, Zapret",  // ps1:843
            "[i] Last installation error: 2026-01-01 00:00 · Port 443 is busy", // ps1:845
        ],
    );
    for (service, line) in [
        // ps1:836
        (
            ServiceState::NotInstalled,
            "[i] Windows service not installed.",
        ),
        // ps1:839
        (
            ServiceState::NotListening {
                state: "Running".to_owned(),
            },
            "[i] Windows service installed but not listening on port 443 (state: Running).",
        ),
    ] {
        world.install.as_mut().unwrap().service = service;
        assert_block(&run(&world, &[Service::Roblox]), &[line]);
    }
    // ps1:1048 `try { Show-InstallState } catch { }`
    world.install = None;
    let done = run(&world, &[Service::Roblox]);
    assert!(
        !done
            .lines
            .iter()
            .any(|line| line == "# Installation status")
    );
}

#[test]
fn addresses_are_tried_in_turn_and_tls13_is_the_last_resort() {
    let mut world = World::healthy();
    world.addresses = |_| Some(vec![SERVER, SECOND]);
    world.probe = Box::new(|_, address, _, _| {
        if address == SECOND {
            Probe::Passed(50)
        } else {
            Probe::Blocked
        }
    });
    let done = run(&world, &[Service::Roblox]);
    assert_block(
        &done,
        &[
            // proxy:2145
            "[i] www.roblox.com direct HTTPS test failed. Trying other methods.",
            "# Methods",
            // proxy:2153
            "[i] Trying methods on the next DNS address (2/2).",
        ],
    );
    // proxy:2186: the other address answers for each host.
    assert_block(&done, &["[+] Roblox · auth.roblox.com: working · 50 ms"]);
    assert_eq!(done.code, 0);

    // Windows 10: only our own TLS 1.3 client gets through.
    world.probe = Box::new(|_, _, _, tls| match tls {
        Tls::Tls13 => Probe::Passed(70),
        _ => Probe::Blocked,
    });
    let mut test = Diagnose::new(Setup {
        services: vec![Service::Roblox],
        system_tls13: false,
        phoenix: false,
        x64: false,
        script_checks: true,
    });
    let done = outcome(world.drive(&mut test, &mut MethodState::default(), usize::MAX));
    assert_block(&done, &["[i] Windows test protocols: TLS 1.2"]); // proxy:2141
    assert_block(
        &done,
        &[
            // proxy:2160
            "[i] The Windows 10 test client only supports TLS 1.2, which failed here. Testing \
             TLS 1.3 as used by browsers and Discord.",
            "[+] splitsni: working · 70 ms",
        ],
    );
    assert_block(&done, &["# TLS 1.3 connectivity tests (splitsni)"]); // proxy:2177
    assert_block(
        &done,
        &["[+] Roblox TLS 1.3 tests passed. Method: splitsni"],
    ); // proxy:2203
    assert_eq!(done.code, 0);
}

#[test]
fn no_working_method_and_an_unreachable_server() {
    let mut world = World::healthy();
    world.probe = Box::new(|_, _, method, _| match method {
        Method::Manual(Mode::Frag) => Probe::NoConnect,
        _ => Probe::Blocked,
    });
    let done = run(&world, &[Service::Roblox]);
    assert_block(&done, &["[i] splitsni: failed"]); // proxy:2168, 2071
    assert_block(
        &done,
        &[
            "[i] frag: server unreachable",
            "# Results", // proxy:2171
            // proxy:2172
            "[!] No method worked on this network. Copy the report and share it on GitHub so \
             we can investigate.",
            "# Results", // proxy:2253
        ],
    );
    assert!(done.saved.is_empty());
    assert_eq!(done.code, 6);

    world.probe = Box::new(|_, _, _, _| Probe::NoConnect);
    let done = run(&world, &[Service::Roblox]);
    assert_block(&done, &["[!] www.roblox.com is unreachable.", "# Results"]); // proxy:2143
}

#[test]
fn urgent_byte_methods_fall_back_per_host() {
    let mut world = World::healthy();
    world.probe = Box::new(|host, _, method, _| match (host, method) {
        // Only oob works for the main host; one host needs disorder, one nothing.
        ("www.roblox.com", Method::Manual(Mode::Oob)) => Probe::Passed(20),
        ("auth.roblox.com", Method::Manual(Mode::Disorder)) => Probe::Passed(33),
        ("gamejoin.roblox.com", Method::Manual(Mode::Oob)) => Probe::NoConnect,
        _ => Probe::Blocked,
    });
    let done = run(&world, &[Service::Roblox]);
    assert_block(
        &done,
        &[
            "# HTTPS connectivity tests (oob)",
            "[+] Roblox · www.roblox.com: working · 20 ms",
            "[+] Roblox · auth.roblox.com: working · 33 ms (disorder)", // proxy:2194
            // The first failure is shown, not the last fallback's.
            "[!] Roblox · gamejoin.roblox.com: server unreachable",
            "[!] Roblox · 1 addresses unreachable.",
        ],
    );
}

#[test]
fn a_second_run_repeats_the_first() {
    let world = World::healthy();
    let mut methods = MethodState::default();
    let first = outcome(world.run(&[Service::Discord], &mut methods, usize::MAX));
    assert_eq!(methods.method, Mode::Split2);
    let second = outcome(world.run(&[Service::Discord], &mut methods, usize::MAX));
    assert_eq!(first.lines, second.lines);
    assert_eq!(first.saved, second.saved);
}

#[test]
fn cancelling_at_any_step_saves_nothing_more() {
    let world = World::healthy();
    let services = [Service::Discord, Service::Roblox, Service::Wattpad];
    let whole = run(&world, &services).actions;
    let save = whole
        .iter()
        .position(|action| matches!(action, Action::Save(_)))
        .unwrap();
    for steps in 0..whole.len() {
        let mut methods = MethodState::default();
        let actions = world.run(&services, &mut methods, steps);
        assert_eq!(actions, whole[..steps]);
        // As in the original, the method is saved once the service tests are over.
        let expected = if steps > save {
            Mode::Split2
        } else {
            Mode::SplitSni
        };
        assert_eq!(methods.method, expected, "after {steps} steps");
    }
}

#[test]
fn an_event_that_does_not_answer_is_ignored() {
    let mut methods = MethodState::default();
    let mut test = Diagnose::new(Setup {
        services: vec![],
        system_tls13: true,
        phoenix: true,
        x64: true,
        script_checks: true,
    });
    let title = test.next(Event::Start, &mut methods);
    assert_eq!(title, Action::Print("# Internet and DNS".to_owned()));
    let query = Action::QueryResolvers {
        host: "discord.com",
    };
    assert_eq!(test.next(Event::Next, &mut methods), query);
    assert_eq!(
        test.next(Event::Bridge(true), &mut methods),
        Action::Done(0)
    );
    assert_eq!(
        test.next(Event::Resolvers(vec![None; 9]), &mut methods),
        Action::Print("[i] Cloudflare 1.1.1.1: no response".to_owned())
    );
}

#[test]
fn provider_lookup_stops_at_the_first_dead_end() {
    let mut world = World::healthy();
    // Cloudflare is silent and the trace answers on neither address.
    world.resolvers = [vec![None; 4], vec![Some(5); 5]].concat();
    world.trace = None;
    let done = run(&world, &[Service::Roblox]);
    assert_block(
        &done,
        &[
            "[i] Provider: unknown",
            // proxy:2243
            "[i] Cloudflare DNS is unavailable on this network. Using a fallback server.",
        ],
    );
    let traces: Vec<_> = done
        .actions
        .iter()
        .filter(|action| matches!(action, Action::Trace { .. }))
        .collect();
    assert_eq!(traces.len(), 2);
    assert!(done.actions.contains(&Action::PreferResolver(4))); // proxy:2240

    world.trace = Some("ip=2001:db8::1\n");
    let done = run(&world, &[Service::Roblox]);
    assert!(
        !done
            .actions
            .iter()
            .any(|a| matches!(a, Action::QueryTxt { .. }))
    );
}

#[test]
fn txt_queries_and_replies() {
    let query = txt_query("AS64500.asn.cymru.com", 7).unwrap();
    assert_eq!(query[query.len() - 5..], [0, 0, 16, 0, 1]);
    let mut reply = query.clone();
    reply[2] = 0x81;
    reply[3] = 0x80;
    reply[7] = 2;
    reply.extend([0xc0, 0x0c, 0, 16, 0, 1, 0, 0, 0, 60, 0, 6, 5]);
    reply.extend(b"a | b");
    // A length byte larger than the record is cut to the record.
    reply.extend([0xc0, 0x0c, 0, 16, 0, 1, 0, 0, 0, 60, 0, 3, 200]);
    reply.extend(b"cd");
    assert_eq!(
        parse_txt(&reply),
        Ok(vec!["a | b".to_owned(), "cd".to_owned()])
    );
    assert_eq!(parse_txt(&query), Err(2));
    reply[3] = 0x83;
    assert_eq!(parse_txt(&reply), Ok(Vec::new()));
    reply[3] = 0x82;
    assert_eq!(parse_txt(&reply), Err(2));
    reply[3] = 0x80;
    for length in 0..reply.len() {
        let _ = parse_txt(&reply[..length]);
        let mut mutated = reply.clone();
        mutated[length] ^= 0xff;
        let _ = parse_txt(&mutated);
    }
}

const EXE: &str = r"C:\Program Files\VasleshKon\VasleshKon-service.exe";

/// A healthy running installation.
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

#[test]
fn machine_facts_give_the_proxy_state() {
    // ps1:852-864
    assert_eq!(proxy_state(&facts(), true), ProxyState::Ready);
    assert_eq!(proxy_state(&facts(), false), ProxyState::NotRouted);
    assert!(bridge_ready(&facts()));

    let mut silent = facts();
    silent.listeners = Ok(Vec::new());
    assert_eq!(proxy_state(&silent, true), ProxyState::NotListening);
    assert!(!bridge_ready(&silent));
    silent.service = Ok(None);
    assert_eq!(proxy_state(&silent, true), ProxyState::Stopped);
    silent.processes = Ok(vec![Process {
        name: "PowerShell".into(),
        pid: 7,
        command_line: Ok(r"powershell -File C:\x\VasleshKon-proxy.ps1".into()),
    }]);
    assert_eq!(proxy_state(&silent, true), ProxyState::NotListening);
    silent.service = Err(Unreadable);
    assert_eq!(proxy_state(&silent, true), ProxyState::Unknown);
}

#[test]
fn machine_facts_give_the_installation_status() {
    let state = |facts: &Facts| install_state(facts, None).unwrap();
    assert_eq!(state(&facts()).service, ServiceState::Running);

    let mut broken = facts();
    broken.listeners = Ok(Vec::new());
    assert_eq!(
        state(&broken).service,
        ServiceState::NotListening {
            state: "Running".into()
        }
    );
    broken.exe_present = Ok(false);
    assert_eq!(
        state(&broken).service,
        ServiceState::NeedsRepair {
            state: "Running".into(),
            startup: "Auto".into()
        }
    );

    let mut blocked = facts();
    blocked.service = Ok(None);
    blocked.listeners = Ok(vec![Listener {
        address: "0.0.0.0:443".parse().unwrap(),
        pid: 9,
    }]);
    blocked.processes = Ok(vec![
        Process {
            name: "nginx".into(),
            pid: 9,
            command_line: Ok(String::new()),
        },
        Process {
            name: "goodbyedpi".into(),
            pid: 11,
            command_line: Ok(String::new()),
        },
    ]);
    let found = install_state(&blocked, Some("note".into())).unwrap();
    assert_eq!(found.service, ServiceState::NotInstalled);
    assert_eq!(found.blocker.as_deref(), Some("nginx (PID 9)"));
    assert_eq!(found.conflicts, ["goodbyedpi"]);
    assert_eq!(found.note.as_deref(), Some("note"));

    blocked.service = Err(Unreadable);
    assert_eq!(install_state(&blocked, None), None);
}

/// VasleshKon-service.cs:141 runs only the service tests.
#[test]
fn without_the_script_checks_the_test_ends_after_its_notes() {
    let world = World::healthy();
    let mut test = Diagnose::new(Setup {
        services: vec![Service::Discord],
        system_tls13: true,
        phoenix: true,
        x64: true,
        script_checks: false,
    });
    let done = outcome(world.drive(&mut test, &mut MethodState::default(), usize::MAX));
    // proxy:2259
    let last = "[i] This test cannot confirm whether Discord starts or updates. Check the log for \
                live connection errors.";
    assert_eq!(done.lines.last().unwrap(), last);
    assert!(done.actions.iter().all(|a| *a != Action::CheckProxy));
    assert_eq!((done.saved, done.code), (vec![Mode::Split2], 0));
}
