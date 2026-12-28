use std::time::Duration;

use serde_json::Value;
use vk_core::config::Mode;
use vk_core::hello::*;
use vk_core::methods::{Method, strategies};

const HOST: &str = "discord.com";

/// A handshake message with the name at offset 56, followed by one more extension.
fn client_hello(name: &[u8]) -> Vec<u8> {
    let size = name.len() as u8;
    let mut rest = vec![3, 3];
    rest.extend(0..32);
    rest.extend([0, 0, 2, 0x13, 1, 1, 0]);
    rest.extend([0, size + 16]);
    rest.extend([0, 0, 0, size + 5, 0, size + 3, 0, 0, size]);
    rest.extend(name);
    rest.extend([0, 0x2b, 0, 3, 2, 3, 4]);
    let mut body = vec![1, 0, 0, rest.len() as u8];
    body.extend(rest);
    body
}

fn record(kind: u8, data: &[u8]) -> Vec<u8> {
    let mut bytes = vec![kind, 3, 1];
    bytes.extend((data.len() as u16).to_be_bytes());
    bytes.extend(data);
    bytes
}

fn header(body: &[u8]) -> [u8; 5] {
    record(22, body)[..5].try_into().unwrap()
}

fn all_methods() -> Vec<Method> {
    let manual = strategies().iter().map(|&mode| Method::Manual(mode));
    manual.chain([Method::Plain, Method::Packed]).collect()
}

fn steps(method: Method, body: &[u8]) -> Vec<Step> {
    let (_, name) = parse_sni(body).unwrap();
    plan(method, header(body), body, name).unwrap()
}

/// What the server reads: urgent bytes removed, TLS records reassembled.
fn received(steps: &[Step]) -> Vec<u8> {
    let mut stream = Vec::new();
    let mut low = false;
    for step in steps {
        match step {
            Step::Send(bytes) => stream.extend(bytes),
            Step::SendUrgent(bytes) => stream.extend(&bytes[..bytes.len() - 1]),
            Step::LowTtl => {
                assert!(!low);
                low = true;
            }
            Step::RestoreTtl => {
                assert!(low);
                low = false;
            }
            Step::Wait(_) => {}
        }
    }
    assert!(!low, "the TTL was left low");

    let mut handshake = Vec::new();
    let mut rest = stream.as_slice();
    while !rest.is_empty() {
        assert_eq!(rest[..3], [22, 3, 1]);
        let size = usize::from(u16::from_be_bytes([rest[3], rest[4]]));
        handshake.extend(&rest[5..5 + size]);
        rest = &rest[5 + size..];
    }
    handshake
}

/// Compact form: `s5` send, `u5` urgent send without its extra byte, `w5` wait.
fn script(steps: &[Step]) -> String {
    let token = |step: &Step| match step {
        Step::Send(bytes) => format!("s{}", bytes.len()),
        Step::SendUrgent(bytes) => {
            assert_eq!(bytes.last(), Some(&b'a'));
            format!("u{}", bytes.len() - 1)
        }
        Step::LowTtl => "low".to_owned(),
        Step::RestoreTtl => "up".to_owned(),
        Step::Wait(time) => format!("w{}", time.as_millis()),
    };
    steps.iter().map(token).collect::<Vec<_>>().join(" ")
}

#[test]
fn every_method_delivers_the_original_handshake() {
    for name in [HOST, "a", "stable.dl2.discordapp.net"] {
        let body = client_hello(name.as_bytes());
        for method in all_methods() {
            assert_eq!(
                received(&steps(method, &body)),
                body,
                "{} {name}",
                method.name()
            );
        }
    }
}

#[test]
fn split_points_order_and_delays_match_the_original() {
    let body = client_hello(HOST.as_bytes());
    assert_eq!(body.len(), 74);
    let ones = |count, wait| format!("s1 w{wait} ").repeat(count);
    let recfrag = format!("s54 w2 {}s3", ones(27, 1));
    let frag = format!("{}s3", ones(76, 2));
    let expected = [
        ("splitsni", "s2 w4 s64 w4 s13"),
        ("split2", "s2 w5 s77"),
        ("tlsrec", "s62 w5 s22"),
        ("tlsrecmid", "s66 w5 s18"),
        ("tlsrec2", "s10 w5 s74"),
        ("oob2", "u1 w5 s78"),
        ("oob", "u62 w5 s17"),
        ("oobmid", "u66 w5 s13"),
        ("oobdis", "u62 w4 low s2 w5 up s15"),
        ("disoob", "low u1 w5 up s78"),
        ("disoobsni", "low u62 w5 up s17"),
        ("splitdis", "s1 w4 low s62 w5 up s16"),
        ("oobtls", "u62 w5 s22"),
        ("disordersni", "low s62 w5 up s17"),
        ("disordertls", "low s62 w5 up s22"),
        ("disorder", "low s2 w5 up s77"),
        ("recfrag", recfrag.as_str()),
        ("multi", "s62 w2 s8 w2 s8 w2 s8 w2 s6 w2 s12 w2"),
        ("frag", frag.as_str()),
        ("plain", "s79"),
        ("packed", "s84"),
    ];
    let methods = all_methods();
    assert_eq!(methods.len(), expected.len());
    for (method, (name, text)) in methods.into_iter().zip(expected) {
        assert_eq!(method.name(), name);
        assert_eq!(script(&steps(method, &body)), text, "{name}");
    }
    // The split is inside the name, not only at the right lengths.
    let Step::Send(first) = &steps(Method::Manual(Mode::TlsRec), &body)[0] else {
        panic!("expected a send");
    };
    assert!(first.ends_with(b"d"));
    assert_eq!(
        steps(Method::Manual(Mode::Split2), &body)[1],
        Step::Wait(Duration::from_millis(5))
    );
}

#[test]
fn plans_are_refused_instead_of_guessed() {
    let body = client_hello(HOST.as_bytes());
    let plain = Method::Plain;
    assert_eq!(
        plan(Method::Manual(Mode::Auto), header(&body), &body, 56..67),
        None
    );
    assert_eq!(plan(plain, header(&body), &body, 56..56), None);
    assert_eq!(plan(plain, header(&body), &body, 70..75), None);
    let huge = vec![0; 65_536];
    assert_eq!(plan(plain, header(&body), &huge, 56..67), None);
    // A name at the very end must not push any method out of bounds.
    for method in all_methods() {
        assert!(plan(method, header(&body), &body, 73..74).is_some());
    }
}

fn read(chunks: &[&[u8]]) -> Result<Option<Hello>, Rejected> {
    let mut reader = HelloReader::default();
    for chunk in chunks {
        if let Some((hello, used)) = reader.push(chunk)? {
            assert!(used <= chunk.len());
            return Ok(Some(hello));
        }
    }
    Ok(None)
}

#[test]
fn a_hello_is_read_across_any_split() {
    let body = client_hello(HOST.as_bytes());
    let whole = record(22, &body);
    let expected = Some(Hello {
        header: header(&body),
        body: body.clone(),
    });
    for cut in 0..=whole.len() {
        let (a, b) = whole.split_at(cut);
        assert_eq!(read(&[a, b]), Ok(expected.clone()), "{cut}");
    }
    let bytes: Vec<_> = whole.chunks(1).collect();
    assert_eq!(read(&bytes), Ok(expected.clone()));
    // The message may also span records.
    for cut in 1..body.len() {
        let two = [record(22, &body[..cut]), record(22, &body[cut..])].concat();
        assert_eq!(read(&[&two]), Ok(expected.clone()), "{cut}");
    }
    // Bytes after the ClientHello belong to the caller.
    let extra = [whole.clone(), vec![20, 3, 3]].concat();
    let (_, used) = HelloReader::default().push(&extra).unwrap().unwrap();
    assert_eq!(used, whole.len());
    for length in 0..whole.len() {
        assert_eq!(read(&[&whole[..length]]), Ok(None), "{length}");
    }
}

#[test]
fn malformed_and_oversized_hellos_are_rejected() {
    let body = client_hello(HOST.as_bytes());
    let message = |length: u32, kind: u8| {
        let mut message = length.to_be_bytes().to_vec();
        message[0] = kind;
        record(22, &message)
    };
    let bad = [
        record(23, &body),
        vec![22, 2, 0, 0, 74],
        vec![22, 3, 1, 0, 0],
        vec![22, 3, 1, 0x40, 1], // 16385 bytes.
        message(35, 1),          // Too short to be a ClientHello.
        message(16381, 1),       // Over the limit.
        message(70, 2),
        record(22, &[body.clone(), vec![0]].concat()),
    ];
    for bytes in bad {
        assert!(read(&[&bytes]).is_err(), "{bytes:?}");
    }
    // 33 records of one byte never finish.
    let slow: Vec<u8> = body.iter().flat_map(|&b| record(22, &[b])).collect();
    assert!(read(&[&slow[..31 * 6]]).is_ok());
    assert!(read(&[&slow[..32 * 6]]).is_err());
}

#[test]
fn server_names_match_the_captured_vectors() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/windows/bridge.json"
    );
    let text = std::fs::read_to_string(path).expect(path);
    let root: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).expect(path);
    let mut checked = 0;
    for case in root["cases"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        match case["fn"].as_str().unwrap() {
            "sni" => {
                let parsed = parse_sni(&base64(&case["inputB64"]));
                assert_eq!(
                    parsed.as_ref().map(|p| p.0.as_str()),
                    case["result"].as_str(),
                    "{name}"
                );
                if let Some((_, range)) = parsed {
                    assert_eq!(range.start as u64, case["nameOffset"], "{name}");
                    assert_eq!(range.len() as u64, case["nameLen"], "{name}");
                }
            }
            "sniPrefixes" => {
                let body = base64(&case["inputB64"]);
                let readable: Vec<u64> = (0..=body.len())
                    .filter(|&length| parse_sni(&body[..length]).is_some())
                    .map(|length| length as u64)
                    .collect();
                let expected: Vec<u64> =
                    serde_json::from_value(case["readableLengths"].clone()).unwrap();
                assert_eq!(readable, expected, "{name}");
            }
            _ => continue,
        }
        checked += 1;
    }
    assert!(checked >= 25, "only {checked} cases ran");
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

/// A ServerHello handshake message.
fn server(version13: bool, random: u8) -> Vec<u8> {
    let mut hello = vec![3, 3];
    hello.extend([random; 32]);
    hello.extend([0, 0x13, 1, 0]);
    if version13 {
        hello.extend([0, 6, 0, 43, 0, 2, 3, 4]);
    }
    message(2, &hello)
}

fn message(kind: u8, data: &[u8]) -> Vec<u8> {
    let mut bytes = (data.len() as u32).to_be_bytes().to_vec();
    bytes[0] = kind;
    bytes.extend(data);
    bytes
}

fn flight(records: &[Vec<u8>]) -> Result<Option<usize>, Rejected> {
    let bytes = records.concat();
    let mut reader = FlightReader::default();
    let mut used = 0;
    // One byte at a time: the answer must not depend on how the bytes arrive.
    for byte in bytes.chunks(1) {
        used += 1;
        if let Some((flight, _)) = reader.push(byte)? {
            assert_eq!(flight, bytes[..used]);
            return Ok(Some(used));
        }
    }
    Ok(None)
}

#[test]
fn server_hellos_are_classified() {
    let classify = |message: Vec<u8>| server_hello(&message[4..]);
    assert_eq!(classify(server(false, 1)), Ok(ServerHello::Tls12));
    assert_eq!(classify(server(true, 1)), Ok(ServerHello::Tls13));

    let mut retry = server(true, 1);
    let random = [
        0xcf, 0x21, 0xad, 0x74, 0xe5, 0x9a, 0x61, 0x11, 0xbe, 0x1d, 0x8c, 0x02, 0x1e, 0x65, 0xb8,
        0x91, 0xc2, 0xa2, 0x11, 0x16, 0x7a, 0xbb, 0x8c, 0x5e, 0x07, 0x9e, 0x09, 0xe2, 0xc8, 0xa8,
        0x33, 0x9c,
    ];
    retry[6..38].copy_from_slice(&random);
    assert_eq!(classify(retry), Ok(ServerHello::Retry));

    let whole = server(true, 1);
    for length in 4..whole.len() {
        // Only the cut right before the extensions still reads as a whole message.
        let parsed = server_hello(&whole[4..length]);
        assert_eq!(parsed.is_ok(), length == 42, "{length}");
    }
    assert!(!is_handshake_reply(&[]));
    assert!(!is_handshake_reply(&[21, 3, 3]));
    assert!(is_handshake_reply(&[22]));
}

#[test]
fn a_flight_ends_at_the_point_the_original_stops() {
    let done = record(22, &message(14, &[]));
    let change = record(20, &[1]);
    let data = record(23, &[0; 8]);
    let tls12 = record(22, &server(false, 1));
    let tls13 = record(22, &server(true, 1));

    let full = [tls12.clone(), done.clone()];
    assert_eq!(flight(&full), Ok(Some(full.concat().len())));
    let split = server(false, 1);
    let halves = [record(22, &split[..10]), record(22, &split[10..]), done];
    assert_eq!(flight(&halves), Ok(Some(halves.concat().len())));
    let resumed = [tls12.clone(), change.clone(), record(22, &[9; 40])];
    assert_eq!(flight(&resumed), Ok(Some(resumed.concat().len())));
    let modern = [tls13.clone(), change.clone(), data.clone()];
    assert_eq!(flight(&modern), Ok(Some(modern.concat().len())));
    assert_eq!(flight(std::slice::from_ref(&tls12)), Ok(None));

    let error = |records: &[Vec<u8>]| flight(records).unwrap_err().0;
    assert_eq!(error(&[record(21, &[2, 40])]), "TLS alert");
    assert_eq!(error(&[change]), "premature ChangeCipherSpec");
    assert_eq!(
        error(&[tls12.clone(), data.clone()]),
        "unexpected TLS record"
    );
    assert_eq!(error(&[data]), "unexpected TLS record");
    assert_eq!(
        error(&[record(22, &message(11, &[]))]),
        "expected ServerHello"
    );
    assert_eq!(error(&[vec![22, 3, 3, 0, 0]]), "invalid TLS record");
    assert_eq!(error(&[vec![22, 3, 3, 0x48, 1]]), "invalid TLS record");
    let endless = [vec![tls12], vec![record(22, &message(11, &[])); 63]].concat();
    assert_eq!(error(&endless), "TLS record limit exceeded");
}

#[test]
fn mutated_input_never_panics() {
    let body = client_hello(HOST.as_bytes());
    let seeds = [
        record(22, &body),
        [record(22, &server(true, 1)), record(23, &[0; 4])].concat(),
    ];
    let mut random = 0x2545_f491_4f6c_dd1d_u64;
    let mut next = move |bound: usize| {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        (random % bound as u64) as usize
    };
    for seed in &seeds {
        for _ in 0..20_000 {
            let mut bytes = seed.clone();
            for _ in 0..=next(4) {
                let position = next(bytes.len());
                bytes[position] = next(256) as u8;
            }
            bytes.truncate(next(bytes.len() + 1));
            let _ = FlightReader::default().push(&bytes);
            let _ = server_hello(&bytes);
            let _ = HelloReader::default().push(&bytes);
            let message = bytes.get(5..).unwrap_or_default();
            if let Some((_, name)) = parse_sni(message) {
                for method in all_methods() {
                    let steps = plan(method, header(message), message, name.clone());
                    assert!(steps.is_some());
                }
            }
        }
    }
}

/// The original's sends, logged from real sockets. Delays are not recorded there.
#[test]
fn sends_match_the_captured_wire_plans() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/windows/wire-plans.json"
    );
    let text = std::fs::read_to_string(path).expect(path);
    let root: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).expect(path);
    let number = |value: &Value| value.as_u64().unwrap() as usize;
    let numbers = |value: &Value| -> Vec<usize> {
        serde_json::from_value(value.clone()).expect("a list of numbers")
    };
    let cases = root["cases"].as_array().unwrap();
    assert!(cases.len() >= 42, "only {} cases", cases.len());
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let strategy = case["strategy"].as_str().unwrap();
        let method = all_methods()
            .into_iter()
            .find(|method| method.name() == strategy)
            .expect(name);
        let start = number(&case["nameOffset"]);
        let steps = plan(
            method,
            base64(&case["hdrB64"]).try_into().unwrap(),
            &base64(&case["bodyB64"]),
            start..start + number(&case["nameLen"]),
        )
        .expect(name);

        let (mut sends, mut urgent, mut low_ttl) = (Vec::new(), Vec::new(), Vec::new());
        let [mut inline, mut received, mut aside]: [Vec<u8>; 3] = Default::default();
        let mut low = false;
        for step in &steps {
            let (bytes, is_urgent) = match step {
                Step::Send(bytes) => (bytes, false),
                Step::SendUrgent(bytes) => (bytes, true),
                Step::LowTtl => {
                    low = true;
                    continue;
                }
                Step::RestoreTtl => {
                    low = false;
                    continue;
                }
                Step::Wait(_) => continue,
            };
            if low {
                low_ttl.push(sends.len());
            }
            inline.extend(bytes);
            if is_urgent {
                urgent.push(sends.len());
                received.extend(&bytes[..bytes.len() - 1]);
                aside.extend(bytes.last());
            } else {
                received.extend(bytes);
            }
            sends.push(bytes.len());
        }
        assert_eq!(sends, numbers(&case["sends"]), "{name}");
        assert_eq!(urgent, numbers(&case["urgentSends"]), "{name}");
        assert_eq!(low_ttl, numbers(&case["lowTtlSends"]), "{name}");
        assert_eq!(inline, base64(&case["inlineB64"]), "{name}");
        assert_eq!(received, base64(&case["receivedB64"]), "{name}");
        let expected_urgent = match &case["urgentB64"] {
            Value::Null => Vec::new(),
            value => base64(value),
        };
        assert_eq!(aside, expected_urgent, "{name}");
    }
}
