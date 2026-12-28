use std::net::Ipv4Addr;
use std::time::Duration;

use serde_json::Value;
use vk_core::config::Dns;
use vk_core::resolver::*;
use vk_core::services::Service;

const PUBLIC: [u8; 4] = [128, 116, 1, 1];
const VOICE: &str = "rotterdam123.discord.media";

fn at(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

fn ip(octets: [u8; 4]) -> Ipv4Addr {
    Ipv4Addr::from(octets)
}

/// A reply to an A query for discord.com with one compressed record per address.
fn reply(code: u8, ttl: u32, addresses: &[[u8; 4]]) -> Vec<u8> {
    let mut packet = build_query("discord.com", 7).unwrap();
    packet[2] = 0x81;
    packet[3] = 0x80 | code;
    packet[7] = addresses.len() as u8;
    for address in addresses {
        packet.extend([0xc0, 0x0c, 0, 1, 0, 1]);
        packet.extend(ttl.to_be_bytes());
        packet.extend([0, 4]);
        packet.extend(address);
    }
    packet
}

fn answer(ttl: u32, addresses: &[[u8; 4]]) -> Answer {
    Answer {
        ips: addresses.iter().copied().map(ip).collect(),
        ttl,
    }
}

#[test]
fn resolvers_follow_the_winner_then_the_preferred_family() {
    assert_eq!(
        DnsState::new(Dns::Auto).resolver_order(),
        [0, 1, 2, 3, 4, 5, 6, 7, 8]
    );
    assert_eq!(DnsState::new(Dns::AdGuard).resolver_order()[0], 6);

    let mut state = DnsState::new(Dns::Google);
    assert_eq!(state.resolver_order(), [4, 5, 0, 1, 2, 3, 6, 7, 8]);
    state.finish("discord.com", Some((8, answer(60, &[PUBLIC]))), 0, at(0));
    assert_eq!(state.resolver_order(), [8, 4, 5, 0, 1, 2, 3, 6, 7]);
    state.network_changed();
    assert_eq!(state.resolver_order()[0], 4);

    let plain: Vec<_> = RESOLVERS
        .iter()
        .filter(|r| matches!(r.endpoint, Endpoint::UnencryptedUdp(_)))
        .map(|r| r.family)
        .collect();
    assert_eq!(plain, [Dns::Quad9, Dns::Quad9]);
    assert_eq!(WAVES.iter().sum::<usize>(), RESOLVERS.len());
}

#[test]
fn queries_are_encoded_and_bad_names_refused() {
    assert_eq!(
        build_query("a.io.", 0x1234).unwrap(),
        [
            0x12, 0x34, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 1, b'a', 2, b'i', b'o', 0, 0, 1, 0, 1
        ]
    );
    let long = "a".repeat(64);
    for bad in ["", "a..b", long.as_str(), "é.com"] {
        assert_eq!(build_query(bad, 0), None, "{bad:?}");
    }
    assert!(id_matches(&[0, 7], &reply(0, 0, &[])));
    assert!(!id_matches(&[0, 8], &reply(0, 0, &[])));
}

#[test]
fn replies_give_public_addresses_and_the_first_ttl() {
    let parsed = parse_answer(&reply(0, 120, &[PUBLIC, [1, 1, 1, 1]]));
    assert_eq!(parsed, Ok(answer(120, &[PUBLIC, [1, 1, 1, 1]])));
    assert_eq!(parse_answer(&reply(3, 0, &[])), Ok(answer(300, &[])));
    assert_eq!(parse_answer(&reply(2, 0, &[])), Err(2));
    assert_eq!(
        parse_answer(&build_query("discord.com", 0).unwrap()),
        Err(2)
    );
    assert_eq!(parse_answer(&[]), Err(2));
    // A TTL with the top bit set counts as zero.
    assert_eq!(parse_answer(&reply(0, u32::MAX, &[PUBLIC])).unwrap().ttl, 0);
}

#[test]
fn private_loopback_and_block_page_answers_are_dropped() {
    let local = [
        [0, 1, 2, 3],
        [10, 0, 0, 1],
        [127, 0, 0, 1],
        [169, 254, 1, 1],
        [172, 16, 0, 1],
        [172, 31, 255, 255],
        [192, 168, 1, 1],
        [100, 64, 0, 1],
        [224, 0, 0, 1],
        [195, 175, 254, 2],
    ];
    assert_eq!(parse_answer(&reply(0, 60, &local)), Ok(answer(60, &[])));
    for neighbor in [[172, 32, 0, 1], [100, 128, 0, 1], [223, 255, 255, 255]] {
        assert!(is_public(ip(neighbor)), "{neighbor:?}");
    }
}

#[test]
fn cut_off_and_self_pointing_replies_stop() {
    let full = reply(0, 60, &[PUBLIC, [1, 1, 1, 1]]);
    let cut = parse_answer(&full[..full.len() - 1]).unwrap();
    assert_eq!(cut.ips, [ip(PUBLIC)]);

    // A question that is a pointer to itself, and counts far beyond the packet.
    let mut looping = vec![0, 0, 0x80, 0, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0];
    looping.extend([0xc0, 12, 0, 1, 0, 1]);
    assert_eq!(parse_answer(&looping), Ok(answer(300, &[])));
}

#[test]
fn only_encrypted_resolvers_may_answer_with_nothing() {
    let nothing = answer(300, &[]);
    assert!(accepts(&RESOLVERS[0], &nothing));
    assert!(!accepts(&RESOLVERS[7], &nothing));
    assert!(accepts(&RESOLVERS[7], &answer(300, &[PUBLIC])));
}

#[test]
fn roblox_names_carry_only_public_addresses() {
    assert_eq!(
        embedded_address("edge-128-116-001-1.roblox.com"),
        Some(ip(PUBLIC))
    );
    for host in [
        "edge-10-0-0-1.roblox.com",
        "edge-127-0-0-1.roblox.com",
        "edge-192-168-0-1.roblox.com",
        "edge-128-116-1-256.roblox.com",
        "edge-128-116-1-+1.roblox.com",
        "edge-128-116-1.roblox.com",
        "a.edge-128-116-1-1.roblox.com",
        "-128-116-1-1.roblox.com",
        "edge-128-116-1-1.example.com",
    ] {
        assert_eq!(embedded_address(host), None, "{host}");
    }
    let mut state = DnsState::new(Dns::Auto);
    assert_eq!(
        state.plan("edge-128-116-1-1.roblox.com", at(0)),
        Plan::Use(vec![ip(PUBLIC)])
    );
}

#[test]
fn scope_follows_the_selected_services() {
    let all = Service::ALL;
    for host in [
        "discord.com",
        "a.b.discord.gg",
        "blox.com",
        "discord-attachments-uploads-prd.storage.googleapis.com",
        "img.wattpad.com",
        "r1.example.googlevideo.com",
        "youtubei.googleapis.com",
        "usher.ttvnw.net",
        "api.kick.com",
        "servers-frontend.fivem.net",
    ] {
        assert!(is_allowed(host, &all), "{host}");
    }
    for host in [
        "notdiscord.com",
        "discord.com.evil.net",
        "googleapis.com",
        "mail.google.com",
        "fake.youtubei.googleapis.com",
        "notkick.com",
        "twitch.tv.invalid",
        "other.cfx.re",
    ] {
        assert!(!is_allowed(host, &all), "{host}");
    }
    assert!(!is_allowed("www.roblox.com", &[Service::Discord]));
    assert!(!is_allowed("wattpad.com", &[Service::Discord]));
}

fn ask(host: &str, kind: u8, found: Option<Vec<Ipv4Addr>>) -> (u8, Vec<Ipv4Addr>) {
    let mut query = build_query(host, 7).unwrap();
    let end = query.len();
    query[end - 3] = kind;
    let reply = answer_query(&query, &[Service::Discord], false, |_| found).unwrap();
    assert_eq!(&reply[..2], [0, 7]);
    assert_eq!(&reply[12..end], &query[12..]);
    let records = reply[end..].chunks(16);
    assert_eq!(records.len(), usize::from(reply[7]));
    let ips = records.map(|r| ip([r[12], r[13], r[14], r[15]])).collect();
    (reply[3] & 0x0f, ips)
}

#[test]
fn local_answers_loop_back_except_for_voice() {
    let loopback = vec![Ipv4Addr::LOCALHOST];
    let real = vec![ip(PUBLIC), ip([1, 1, 1, 1])];
    assert_eq!(ask("Discord.COM", 1, None), (0, loopback.clone()));
    assert_eq!(ask("latency.discord.media", 1, None), (0, loopback.clone()));
    assert_eq!(ask("discord.media", 1, None), (0, loopback));
    assert_eq!(ask(VOICE, 1, Some(real.clone())), (0, real));
    assert_eq!(ask(VOICE, 1, Some(Vec::new())), (3, Vec::new()));
    assert_eq!(ask(VOICE, 1, None), (2, Vec::new()));
    assert_eq!(ask("example.com", 1, None), (5, Vec::new()));
    assert_eq!(ask("discord.com", 28, None), (0, Vec::new()));

    let services = [Service::Discord];
    // With all of its ports the proxy takes voice too, and nothing is looked up.
    let query = build_query(VOICE, 7).unwrap();
    let proxied = answer_query(&query, &services, true, |_| panic!()).unwrap();
    assert!(proxied.ends_with(&[127, 0, 0, 1]));
    assert_eq!(
        answer_query(&reply(0, 0, &[]), &services, false, |_| None),
        None
    );
    assert_eq!(answer_query(&[0; 16], &services, false, |_| None), None);
}

#[test]
fn discord_uploads_use_only_the_dedicated_host_and_never_discord_edge_ips() {
    let host = "discord-attachments-uploads-prd.storage.googleapis.com";
    let discord = [Service::Discord];
    assert!(Service::Discord.domains().contains(&host));
    assert!(is_allowed(host, &discord));
    assert!(!is_allowed(host, &[Service::Roblox]));
    for other in [
        "storage.googleapis.com",
        "example.storage.googleapis.com",
        &format!("other.{host}"),
    ] {
        assert!(!is_allowed(other, &discord));
    }
    let mut state = DnsState::new(Dns::Auto);
    assert_eq!(state.finish(host, None, 0, at(0)), None);
}

#[test]
fn failed_upload_route_discovery_does_not_pin_a_denied_route() {
    let host = vk_core::services::DISCORD_UPLOAD;
    let mut state = DnsState::new(Dns::Auto);
    let response = state.finish(host, Some((0, answer(0, &[PUBLIC]))), 0, at(0));
    assert_eq!(response, Some(vec![ip(PUBLIC)]));
    assert_eq!(state.plan(host, at(1)), Plan::Query);
}

#[test]
fn negative_refresh_cannot_pin_an_expired_gateway_forever() {
    let host = "gateway.discord.gg";
    let mut state = DnsState::new(Dns::Auto);
    state.finish(host, Some((0, answer(60, &[PUBLIC]))), 0, at(0));
    assert!(matches!(state.plan(host, at(60)), Plan::UseAndRefresh(_)));
    state.finish(host, Some((0, answer(60, &[]))), 0, at(61));
    assert_eq!(state.plan(host, at(62)), Plan::Query);
}

#[test]
fn old_network_replies_cannot_change_resolver_or_interrupt_a_new_refresh() {
    let mut state = DnsState::new(Dns::Auto);
    state.network_changed();
    state.finish(VOICE, Some((0, answer(60, &[PUBLIC]))), 1, at(0));
    assert!(matches!(state.plan(VOICE, at(60)), Plan::UseAndRefresh(_)));
    state.finish(VOICE, Some((8, answer(60, &[PUBLIC]))), 0, at(61));
    assert_eq!(state.resolver_order()[0], 0);
    assert!(matches!(state.plan(VOICE, at(62)), Plan::Use(_)));
}

#[test]
fn lifetimes_are_clamped_and_stale_entries_refresh_once() {
    for (ttl, lifetime) in [(0, 60), (59, 60), (300, 300), (86_400, 1800)] {
        let mut state = DnsState::new(Dns::Auto);
        state.finish("discord.com", Some((0, answer(ttl, &[PUBLIC]))), 0, at(10));
        let ips = vec![ip(PUBLIC)];
        assert_eq!(
            state.plan("discord.com", at(9 + lifetime)),
            Plan::Use(ips.clone())
        );
        let expired = at(10 + lifetime);
        assert_eq!(
            state.plan("discord.com", expired),
            Plan::UseAndRefresh(ips.clone())
        );
        assert_eq!(state.plan("discord.com", expired), Plan::Use(ips.clone()));
        // A failed refresh may be tried again.
        state.finish("discord.com", None, 0, expired);
        assert_eq!(state.plan("discord.com", expired), Plan::UseAndRefresh(ips));
    }
}

#[test]
fn update_hosts_never_use_expired_addresses() {
    let host = "updates.discord.com";
    let mut state = DnsState::new(Dns::Auto);
    state.finish(host, Some((0, answer(60, &[PUBLIC]))), 0, at(0));
    assert_eq!(state.plan(host, at(60)), Plan::Query);
}

#[test]
fn silence_falls_back_for_discord_but_a_negative_answer_does_not() {
    let mut state = DnsState::new(Dns::Auto);
    let fallback = Some(DISCORD_FALLBACK.to_vec());
    assert_eq!(state.finish("discord.com", None, 0, at(0)), fallback);
    assert_eq!(state.finish(VOICE, None, 0, at(0)), None);
    assert_eq!(state.finish("www.roblox.com", None, 0, at(0)), None);

    for host in [
        "www.youtube.com",
        "api.kick.com",
        "usher.ttvnw.net",
        "servers-frontend.fivem.net",
    ] {
        assert_eq!(state.finish(host, None, 0, at(0)), None);
    }
    let negative = state.finish("discord.com", Some((0, answer(300, &[]))), 0, at(0));
    assert_eq!(negative, Some(Vec::new()));
    assert_eq!(state.plan("discord.com", at(0)), Plan::Query);
}

#[test]
fn late_replies_from_an_earlier_network_are_not_used() {
    let mut state = DnsState::new(Dns::Auto);
    let before = state.network();
    state.network_changed();
    let late = Some((0, answer(300, &[PUBLIC])));

    assert_eq!(state.finish("www.roblox.com", late, before, at(0)), None);
    assert_eq!(state.plan("www.roblox.com", at(0)), Plan::Query);
}

#[test]
fn only_the_addresses_that_failed_are_forgotten() {
    let mut state = DnsState::new(Dns::Auto);
    state.finish("discord.com", Some((0, answer(60, &[PUBLIC]))), 0, at(0));
    state.forget("discord.com", &[ip([1, 1, 1, 1])]);
    assert_ne!(state.plan("discord.com", at(0)), Plan::Query);
    state.forget("discord.com", &[ip(PUBLIC)]);
    assert_eq!(state.plan("discord.com", at(0)), Plan::Query);
}

#[test]
fn mutated_packets_never_panic() {
    let seeds = [
        reply(0, 60, &[PUBLIC, [1, 1, 1, 1]]),
        build_query(VOICE, 7).unwrap(),
    ];
    let mut random = 0x2545_f491_4f6c_dd1d_u64;
    let mut next = move |bound: usize| {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        (random % bound as u64) as usize
    };
    for seed in &seeds {
        for _ in 0..50_000 {
            let mut packet = seed.clone();
            for _ in 0..=next(4) {
                let position = next(packet.len());
                packet[position] = next(256) as u8;
            }
            packet.truncate(next(packet.len() + 1));
            let _ = parse_answer(&packet);
            let _ = answer_query(&packet, &Service::ALL, false, |_| None);
        }
    }
}

fn base64(value: &Value) -> Vec<u8> {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let (mut bytes, mut buffer, mut bits) = (Vec::new(), 0u32, 0);
    for symbol in value.as_str().unwrap().bytes().filter(|&s| s != b'=') {
        let index = ALPHABET.iter().position(|&known| known == symbol).unwrap();
        buffer = buffer << 6 | index as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push((buffer >> bits) as u8);
        }
    }
    bytes
}

/// Replies of the original's local listener. None of the cases needs a lookup.
#[test]
fn local_answers_match_the_captured_vectors() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/windows/dns-answers.json"
    );
    let text = std::fs::read_to_string(path).expect(path);
    let root: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).expect(path);
    let cases = root["cases"].as_array().unwrap();
    assert!(cases.len() >= 52, "only {} cases", cases.len());
    for case in cases {
        let name = case["name"].as_str().unwrap();
        // The captured query may sit in a larger buffer.
        let query = base64(&case["queryB64"]);
        let query = &query[..case["length"].as_u64().unwrap() as usize];
        let services: Vec<Service> = match case["services"].as_array() {
            None => Service::ALL.to_vec(),
            Some(names) => Service::ALL
                .into_iter()
                .filter(|service| names.iter().any(|n| n == service.name()))
                .collect(),
        };
        let reply = answer_query(query, &services, false, |host| {
            panic!("{name}: resolved {host}")
        });
        let expected = case["answerB64"]
            .is_string()
            .then(|| base64(&case["answerB64"]));
        assert_eq!(reply, expected, "{name}");
    }
}
