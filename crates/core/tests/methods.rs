use std::net::IpAddr;
use std::time::Duration;

use serde_json::Value;
use vk_core::config::Mode;
use vk_core::methods::*;

const HOST: &str = "discord.com";
const UPDATE: &str = "updates.discord.com";
const DL2: &str = "stable.dl2.discordapp.net";

fn at(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

fn ip(last: u8) -> IpAddr {
    IpAddr::from([192, 0, 2, last])
}

fn manual(mode: Mode) -> Method {
    Method::Manual(mode)
}

fn names(order: &[Method]) -> Vec<&'static str> {
    order.iter().map(|method| method.name()).collect()
}

#[test]
fn interleaved_voice_gateways_keep_independent_retry_state() {
    let mut state = MethodState::default();
    let a = "c-fra1.discord.media";
    let b = "c-fra2.discord.media";
    assert_eq!(state.voice_port(a, 2053, at(0)), 2053);
    assert_eq!(state.voice_port(b, 2053, at(1)), 2053);
    assert_eq!(state.voice_port(a, 2053, at(2)), 443);
    assert_eq!(state.voice_port(b, 2053, at(3)), 443);
}

#[test]
fn voice_retries_use_https_once_and_never_switch_other_hosts() {
    let host = "c-fra1-test.discord.media";
    let mut state = MethodState::default();
    assert_eq!(state.voice_port(host, 2053, at(0)), 2053);
    assert_eq!(state.voice_port("other.discord.media", 2053, at(6)), 2053);
    assert_eq!(state.voice_port(host, 2053, at(19)), 443);
    assert_eq!(state.voice_port(host, 2053, at(26)), 2053);
    assert_eq!(state.voice_port(host, 2053, at(80)), 2053);
    state.network_changed();
    assert_eq!(state.voice_port(host, 2053, at(82)), 2053);
    assert_eq!(state.voice_port(host, 443, at(84)), 443);
    assert_eq!(state.voice_port(host, 8443, at(86)), 8443);
    assert_eq!(state.voice_port("c-fra1.example.com", 2053, at(90)), 2053);
    assert_eq!(state.voice_port("c-fra1.example.com", 2053, at(95)), 2053);
}

#[test]
fn scores_add_oob_and_fragment_penalties() {
    for &mode in strategies() {
        let penalty = match mode {
            Mode::Oob2
            | Mode::Oob
            | Mode::OobMid
            | Mode::OobDis
            | Mode::DisOob
            | Mode::DisOobSni
            | Mode::OobTls => 25,
            Mode::RecFrag | Mode::Multi => 10,
            Mode::Frag => 30,
            _ => 0,
        };
        assert_eq!(score(mode, 100), 100 + penalty, "{}", mode.name());
        assert_eq!(
            should_recheck(mode),
            matches!(mode, Mode::RecFrag | Mode::Multi | Mode::Frag)
        );
    }
    assert_eq!(strategies().len(), 19);
}

#[test]
fn replacement_needs_more_than_forty_points() {
    assert!(!prefer_measured(Mode::Split2, 100, Mode::TlsRec, 140));
    assert!(prefer_measured(Mode::Split2, 100, Mode::TlsRec, 141));
    // Penalties count: frag at 111 ms scores 141.
    assert!(prefer_measured(Mode::Split2, 100, Mode::Frag, 111));
}

#[test]
fn best_is_confirmed_and_ties_keep_strategy_order() {
    let passed = [
        (Mode::Frag, 60),
        (Mode::TlsRec, 100),
        (Mode::Split2, 100),
        (Mode::Oob, 75),
    ];
    let mut probed = Vec::new();
    let best = pick_best(&passed, |mode| {
        probed.push(mode);
        mode == Mode::Oob
    });
    assert_eq!(best, Some(Mode::Oob));
    assert_eq!(probed, [Mode::Frag, Mode::Split2, Mode::TlsRec, Mode::Oob]);
    assert_eq!(pick_best(&passed, |_| false), None);
}

#[test]
fn saved_state_accepts_only_the_current_version_and_known_names() {
    assert_eq!(format_saved(Mode::TlsRec2), "v9:tlsrec2");
    assert_eq!(
        parse_saved("\u{feff} v9:tlsrec2\r\n".as_bytes()),
        Some(Mode::TlsRec2)
    );
    for text in [
        "",
        "tlsrec2",
        "v8:tlsrec2",
        "V9:tlsrec2",
        "v9:",
        "v9:auto",
        "v9:plain",
        "v9:nope",
    ] {
        assert_eq!(parse_saved(text.as_bytes()), None, "{text:?}");
    }
}

#[test]
fn order_follows_mode_host_memory_and_update_rules() {
    let mut state = MethodState::default();
    assert_eq!(
        state.build_order(DL2, Mode::Frag, at(0)),
        [manual(Mode::Frag)]
    );
    assert_eq!(
        names(&state.build_order(HOST, Mode::Auto, at(0))),
        ["splitsni"]
    );
    assert_eq!(
        names(&state.build_order(UPDATE, Mode::Auto, at(0))),
        ["splitsni", "split2", "plain", "packed"]
    );

    state.method = Mode::Oob;
    assert_eq!(
        names(&state.build_order(DL2, Mode::Auto, at(0))),
        [
            "splitsni",
            "split2",
            "plain",
            "packed",
            "tlsrec",
            "tlsrecmid",
            "tlsrec2",
            "splitdis",
            "disordertls",
            "recfrag",
            "multi",
            "oob"
        ]
    );

    state.connected(HOST, manual(Mode::Multi), &[], ip(1));
    assert_eq!(
        names(&state.build_order(HOST, Mode::Auto, at(0))),
        ["multi", "oob"]
    );
}

#[test]
fn failed_methods_return_after_sixty_seconds() {
    let mut state = MethodState::default();
    let split = manual(Mode::SplitSni);
    state.connected(UPDATE, split, &[], ip(1));
    state.failed(UPDATE, &[split], at(10));
    state.failed(UPDATE, &[split], at(30)); // A new failure extends the expiry.

    assert!(state.is_dead(UPDATE, split, at(89)));
    assert_eq!(
        names(&state.build_order(UPDATE, Mode::Auto, at(89))),
        ["split2", "plain", "packed"]
    );
    assert!(!state.is_dead(UPDATE, split, at(90)));
}

#[test]
fn a_drop_does_not_extend_the_expiry() {
    let mut state = MethodState::default();
    state.dropped(HOST, manual(Mode::SplitSni), &[ip(1)], 0, at(0));
    state.dropped(HOST, manual(Mode::Split2), &[ip(1)], 0, at(50));

    assert_eq!(
        names(&state.build_order(HOST, Mode::Auto, at(59))),
        ["tlsrec"]
    );
    assert!(!state.is_dead(HOST, manual(Mode::Split2), at(60)));
}

#[test]
fn when_every_method_is_dead_the_global_one_is_retried() {
    let mut state = MethodState::default();
    for &mode in strategies() {
        state.dropped(HOST, manual(mode), &[ip(1)], 0, at(0));
    }
    assert_eq!(
        names(&state.build_order(HOST, Mode::Auto, at(1))),
        ["splitsni"]
    );
    assert!(!state.is_dead(HOST, manual(Mode::Frag), at(1)));
}

#[test]
fn outages_and_ordinary_hosts_are_not_blacklisted_by_a_failed_request() {
    let mut state = MethodState::default();
    let split = manual(Mode::SplitSni);
    state.failed(UPDATE, &[], at(0)); // Nothing connected: an outage.
    state.failed(HOST, &[split], at(0));

    assert!(!state.is_dead(UPDATE, split, at(1)));
    assert!(!state.is_dead(HOST, split, at(1)));
}

#[test]
fn global_method_changes_after_it_fails_twice() {
    let mut state = MethodState::default();
    let blocked = [manual(Mode::SplitSni)];
    let used = manual(Mode::TlsRec);
    assert_eq!(state.connected(HOST, used, &blocked, ip(1)), None);
    assert_eq!(
        state.connected(HOST, used, &blocked, ip(1)),
        Some(Mode::TlsRec)
    );
    assert_eq!(state.method, Mode::TlsRec);
}

#[test]
fn network_change_forgets_hosts_and_streaks_but_keeps_the_global_method() {
    let mut state = MethodState::default();
    state.method = Mode::TlsRec;
    let tls = manual(Mode::TlsRec);
    let addresses = [ip(1), ip(2)];
    state.connected(HOST, manual(Mode::Multi), &[tls], ip(1));
    state.connected(UPDATE, tls, &[], ip(2));
    state.dropped(DL2, tls, &addresses, 0, at(0));

    state.network_changed();

    assert_eq!(state.method, Mode::TlsRec);
    assert_eq!(state.build_order(HOST, Mode::Auto, at(1)), [tls]);
    assert_eq!(state.update_start(UPDATE, &addresses), 0);
    assert!(!state.is_dead(DL2, tls, at(1)));
    // The earlier failure no longer counts toward replacing the global method.
    assert_eq!(
        state.connected(HOST, manual(Mode::Multi), &[tls], ip(1)),
        None
    );
}

#[test]
fn update_tries_rotate_addresses_and_move_past_a_dropped_one() {
    let (a, b) = (manual(Mode::SplitSni), Method::Plain);
    assert_eq!(
        update_attempts(&[a, b], 2, 1),
        [(a, 1), (b, 0), (a, 0), (b, 1)]
    );
    assert_eq!(update_attempts(&[a, b], 9, 0).len(), 10);
    assert!(update_attempts(&[a], 0, 0).is_empty());

    let addresses = [ip(1), ip(2)];
    let mut state = MethodState::default();
    state.connected(UPDATE, a, &[], ip(2));
    assert_eq!(state.update_start(UPDATE, &addresses), 1);
    state.dropped(UPDATE, a, &addresses, 1, at(0));
    assert_eq!(state.update_start(UPDATE, &addresses), 0);
}

#[test]
fn only_silent_early_closes_count_as_drops() {
    assert!(is_drop(HOST, 0, Duration::from_millis(1999)));
    assert!(!is_drop(HOST, 0, at(2)));
    assert!(!is_drop(HOST, 1, at(0)));
    assert!(is_drop(DL2, 0, at(600)));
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

/// Vectors captured from the original. Cases it can reach only through broken state or
/// file-system behaviour are skipped.
#[test]
fn matches_the_captured_learning_vectors() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/windows/learning.json"
    );
    let text = std::fs::read_to_string(path).expect(path);
    let root: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).expect(path);

    let number = |value: &Value| value.as_i64().unwrap();
    let mode = |value: &Value| strategies()[number(value) as usize];
    let method = |value: &Value| match number(value) {
        -2 => Method::Plain,
        -3 => Method::Packed,
        _ => manual(mode(value)),
    };
    let mut checked = 0;
    for case in root["cases"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        match case["fn"].as_str().unwrap() {
            "score" => {
                // A failed probe has no time here, so it is never scored.
                let Ok(ms) = u32::try_from(number(&case["ms"])) else {
                    continue;
                };
                let measured = score(mode(&case["index"]), ms);
                assert_eq!(i64::from(measured), number(&case["score"]), "{name}");
                assert_eq!(
                    should_recheck(mode(&case["index"])),
                    case["recheck"],
                    "{name}"
                );
            }
            "prefer" => {
                // A failed probe has no time here, so it is never compared.
                let time = |key: &str| u32::try_from(number(&case[key])).ok();
                let result = match (time("candidateMs"), time("currentMs")) {
                    (Some(a), Some(b)) => {
                        prefer_measured(mode(&case["candidate"]), a, mode(&case["current"]), b)
                    }
                    _ => false,
                };
                assert_eq!(result, case["result"], "{name}");
            }
            "IsDeadForHost" => {
                let Some(expires_in) = case["expiresIn"].as_i64() else {
                    continue;
                };
                let now = 200_000;
                let mut state = MethodState::default();
                let recorded = at((now + expires_in - 60) as u64);
                for dead in case["dead"].as_array().unwrap() {
                    state.dropped("a.example", method(dead), &[], 0, recorded);
                }
                let host = case["host"].as_str().unwrap();
                let dead = state.is_dead(host, method(&case["method"]), at(now as u64));
                assert_eq!(dead, case["result"], "{name}");
            }
            "attempts" => {
                let methods: Vec<_> = case["methods"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(method)
                    .collect();
                let count = number(&case["addresses"]).max(0) as usize;
                let plan: Vec<_> =
                    update_attempts(&methods, count, number(&case["start"]) as usize)
                        .into_iter()
                        .map(|(used, address)| {
                            let id = match used {
                                Method::Plain => -2,
                                Method::Packed => -3,
                                Method::Manual(mode) => mode as i64 - 1,
                            };
                            format!("{id}@{address}")
                        })
                        .collect();
                assert_eq!(plan.join(" "), case["plan"].as_str().unwrap(), "{name}");
            }
            "load" => {
                if case["cached"] == true || !case["fileB64"].is_string() {
                    continue;
                }
                let loaded =
                    parse_saved(&base64(&case["fileB64"])).unwrap_or(mode(&case["before"]));
                assert_eq!(loaded, mode(&case["after"]), "{name}");
            }
            "save" => {
                if !case["savedB64"].is_string() {
                    continue;
                }
                let written = format_saved(mode(&case["index"]));
                assert_eq!(written.as_bytes(), base64(&case["savedB64"]), "{name}");
            }
            "ExpireHostFailures" => continue, // Same vectors as IsDeadForHost.
            other => panic!("unknown vector kind {other}"),
        }
        checked += 1;
    }
    assert!(checked >= 70, "only {checked} cases ran");
}
