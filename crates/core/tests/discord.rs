use serde_json::Value;
use vk_core::discord::*;
use vk_core::hello::Rejected;

const PORT: u16 = 44380;

#[test]
fn routes_and_rewrites_match_the_captured_vectors() {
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
            "route" => {
                let Some(target) = case["target"].as_str() else {
                    continue;
                };
                let found = route(target);
                assert_eq!(found.is_some(), case["ok"], "{name}");
                assert_eq!(found.map(|r| r.host), case["host"].as_str(), "{name}");
                assert_eq!(found.map(|r| r.path), case["path"].as_str(), "{name}");
                assert_eq!(
                    found.is_some_and(|r| r.rewrite_manifest),
                    case["rewriteManifest"],
                    "{name}"
                );
            }
            "rewrite" => {
                let port = u16::try_from(case["port"].as_i64().unwrap());
                let (Some(input), Ok(port)) = (case["input"].as_str(), port) else {
                    continue;
                };
                assert_eq!(rewrite_manifest(input, port), case["output"], "{name}");
            }
            _ => continue,
        }
        checked += 1;
    }
    assert!(checked >= 50, "only {checked} cases ran");
}

fn read(head: &[u8]) -> Result<Option<Request>, Stop> {
    Ok(RequestReader::default()
        .push(head)?
        .map(|(request, _)| request))
}

fn get(target: &str, headers: &str) -> Result<Option<Request>, Stop> {
    read(format!("GET {target} HTTP/1.1\r\n{headers}\r\n").as_bytes())
}

fn refused(refusal: Refusal) -> Result<Option<Request>, Stop> {
    Err(Stop::Refuse(refusal))
}

fn sent(request: &Request) -> &str {
    std::str::from_utf8(&request.message).unwrap()
}

#[test]
fn only_allowed_headers_go_upstream() {
    let headers = "Host: other.test\r\naccept: a\r\nCookie: secret\r\nAuthorization: x\r\n\
                   Range: bytes=0-1\r\nACCEPT: b\r\nIf-None-Match:\t\"v\"\t\r\njunk\r\n: x\r\n";
    let request = get("/distributions/a", headers).unwrap().unwrap();
    assert_eq!(
        sent(&request),
        "GET /distributions/a HTTP/1.1\r\nHost: updates.discord.com\r\n\
         User-Agent: Discord-Updater/1\r\naccept: b\r\nRange: bytes=0-1\r\n\
         If-None-Match: \"v\"\r\nAccept-Encoding: identity\r\nConnection: close\r\n\r\n"
    );
    assert!(request.rewrite_manifest);

    let request = read(b"head /_dl/dl.discordapp.net/a HTTP/1.1\nUser-Agent: D\n\n")
        .unwrap()
        .unwrap();
    assert_eq!(request.method, Method::Head);
    assert_eq!(
        sent(&request),
        "HEAD /a HTTP/1.1\r\nHost: dl.discordapp.net\r\nUser-Agent: D\r\n\
         Accept-Encoding: identity\r\nConnection: close\r\n\r\n"
    );
}

#[test]
fn requests_end_with_the_original_status() {
    for method in ["POST", "CONNECT", "OPTIONS", "GETX", ""] {
        let head = format!("{method} /distributions/a HTTP/1.1\r\n\r\n");
        assert_eq!(
            read(head.as_bytes()),
            refused(Refusal::MethodNotAllowed),
            "{head}"
        );
    }
    assert_eq!(get("/api", ""), refused(Refusal::Forbidden));
    assert_eq!(read(b"GET /a\r\n"), refused(Refusal::BadRequest));
    assert!(matches!(read(b"\r\n"), Err(Stop::Close(_))));
}

#[test]
fn request_lines_and_header_counts_are_limited() {
    let long = "x".repeat(4096);
    assert!(matches!(read(long.as_bytes()), Err(Stop::Close(_))));
    assert!(matches!(
        get("/distributions/a", &long),
        Err(Stop::Close(_))
    ));
    // The longest line that fits: 4095 bytes before the line feed.
    let fits = format!("Accept: {}\r\n", "a".repeat(4095 - 9));
    assert!(get("/distributions/a", &fits).unwrap().is_some());

    // The 64th header ends the head, as in the original.
    let many = format!(
        "GET /distributions/a HTTP/1.1\r\n{}Range: late\r\n",
        "X: 1\r\n".repeat(64)
    );
    let request = read(many.as_bytes()).unwrap().unwrap();
    assert!(!sent(&request).contains("late"));
}

#[test]
fn a_request_head_is_read_across_any_split() {
    let head = b"GET /distributions/a HTTP/1.1\r\nAccept: a\r\n\r\n";
    let whole = read(head).unwrap().unwrap();
    for cut in 0..head.len() {
        let mut reader = RequestReader::default();
        assert_eq!(reader.push(&head[..cut]), Ok(None), "{cut}");
        let (request, used) = reader.push(&head[cut..]).unwrap().unwrap();
        assert_eq!((request, used), (whole.clone(), head.len() - cut));
    }
}

#[test]
fn stricter_than_original_control_bytes_in_request_headers_get_400() {
    for value in ["a\rHost: other.test", "a\0b", "a\x0bb", "a\x7fb"] {
        for name in ["User-Agent", "Accept", "Range", "If-Modified-Since"] {
            let headers = format!("{name}: {value}\r\n");
            assert_eq!(
                get("/distributions/a", &headers),
                refused(Refusal::BadRequest),
                "{headers:?}"
            );
        }
    }
    // Tab is allowed, and headers that are not forwarded are ignored.
    let fine = "Accept: a\tb\r\nCookie: a\rb\r\n";
    assert!(get("/distributions/a", fine).unwrap().is_some());
}

#[test]
fn no_path_form_changes_the_host() {
    const HOSTS: [&str; 6] = [
        "updates.discord.com",
        "dl2.discordapp.net",
        "stable.dl2.discordapp.net",
        "canary.dl2.discordapp.net",
        "ptb.dl2.discordapp.net",
        "dl.discordapp.net",
    ];
    let tricks = [
        "//other.test/a",
        "@other.test/a",
        "%2F%2Fother.test",
        "%40other.test",
        "%0d%0aHost:%20other.test",
        "%2e%2e/%2e%2e/a",
        "?u=https://other.test",
        "#@other.test",
        ":443@other.test",
        "\\\\other.test",
        "/../a",
        "http://other.test/",
    ];
    let prefixes = [
        "",
        "/distributions/",
        "/_dl/",
        "/_dl/dl2.discordapp.net",
        "/_dl/dl2.discordapp.net/",
        "/_dl/other.test",
        "http://updates.discord.com/distributions/",
    ];
    let mut served = 0;
    for prefix in prefixes {
        for trick in tricks {
            let target = format!("{prefix}{trick}");
            let Ok(Some(request)) = get(&target, "Host: other.test\r\n") else {
                continue;
            };
            served += 1;
            assert!(HOSTS.contains(&request.host), "{target}");
            let lines: Vec<_> = sent(&request).split("\r\n").collect();
            assert!(lines[0].starts_with("GET /"), "{target}");
            let hosts: Vec<_> = lines.iter().filter(|l| l.starts_with("Host:")).collect();
            assert_eq!(hosts, [&format!("Host: {}", request.host)], "{target}");
        }
    }
    assert!(served > 10, "only {served} were served");
}

#[test]
fn refusals_carry_the_original_status() {
    let text = |refusal: Refusal| String::from_utf8(refusal.response()).unwrap();
    assert_eq!(
        text(Refusal::Forbidden),
        "HTTP/1.1 403 Forbidden\r\nContent-Type: text/plain; charset=utf-8\r\n\
         Content-Length: 14\r\nConnection: close\r\n\r\nForbidden path"
    );
    for (refusal, status) in [
        (Refusal::BadRequest, "400"),
        (Refusal::MethodNotAllowed, "405"),
        (Refusal::ConnectFailed, "502"),
        (Refusal::EmptyResponse, "502"),
        (Refusal::IncompleteResponse, "502"),
    ] {
        assert!(text(refusal).starts_with(&format!("HTTP/1.1 {status} ")));
    }
}

fn reader(method: &str, target: &str) -> ResponseReader {
    let head = format!("{method} {target} HTTP/1.1\r\n\r\n");
    ResponseReader::new(&read(head.as_bytes()).unwrap().unwrap(), PORT)
}

fn manifest() -> ResponseReader {
    reader("GET", "/distributions/a")
}

/// Feeds the response one byte at a time, then closes.
fn respond(mut reader: ResponseReader, bytes: &[u8]) -> Result<Relay, Stop> {
    for byte in bytes.chunks(1) {
        if let Some((relay, _)) = reader.push(byte)? {
            return Ok(relay);
        }
    }
    reader.end().map(Relay::Complete).map_err(Stop::Refuse)
}

fn complete(body_head: &str, body: &str) -> Relay {
    Relay::Complete(format!("HTTP/1.1 200 OK\r\n{body_head}\r\n{body}").into_bytes())
}

const URL: &str = "https://dl2.discordapp.net/a";
const LOCAL: &str = "http://127.0.0.1:44380/_dl/dl2.discordapp.net/a";

#[test]
fn manifests_are_rewritten_under_every_framing() {
    let length = format!("Content-Length: {}\r\n\r\n{URL}", URL.len());
    let chunked = format!(
        "Transfer-Encoding: Chunked\r\nContent-Length: 1\r\n\r\n{:x}\r\n{URL}\r\n0\r\n\r\n",
        URL.len()
    );
    let close = format!("\r\n{URL}");
    let expected = complete(
        &format!(
            "Content-Type: json\r\nLocation: {LOCAL}\r\nContent-Length: {}\r\n\
             Connection: close\r\n",
            LOCAL.len()
        ),
        LOCAL,
    );
    for framing in [length, chunked, close] {
        let upstream = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: json\r\nSet-Cookie: x\r\nLocation: {URL}\r\n{framing}"
        );
        assert_eq!(
            respond(manifest(), upstream.as_bytes()),
            Ok(expected.clone()),
            "{upstream}"
        );
    }
    let empty = b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n";
    assert_eq!(
        respond(manifest(), empty),
        Ok(complete("Content-Length: 0\r\nConnection: close\r\n", ""))
    );
}

#[test]
fn stricter_than_original_truncated_manifest_gets_502() {
    let incomplete = Err(Stop::Refuse(Refusal::IncompleteResponse));
    let cut = [
        "Content-Length: 5\r\n\r\nab",
        "Content-Length: junk\r\n\r\nab",
        "Content-Length: -1\r\n\r\nab",
        "Transfer-Encoding: chunked\r\n\r\n5\r\nab",
        "Transfer-Encoding: chunked\r\n\r\n2\r\nab\r\n",
        "Transfer-Encoding: chunked\r\n\r\n2\r\nab\r\n0\r\n",
        "Content-Type: x\r\n",
    ];
    for rest in cut {
        let upstream = format!("HTTP/1.1 200 OK\r\n{rest}");
        assert_eq!(
            respond(manifest(), upstream.as_bytes()),
            incomplete,
            "{rest:?}"
        );
    }
    assert_eq!(respond(manifest(), b"HTTP/1.1 2"), incomplete);
    let empty = Err(Stop::Refuse(Refusal::EmptyResponse));
    assert_eq!(respond(manifest(), b""), empty);
    assert_eq!(respond(manifest(), b"\r\n"), empty);
}

#[test]
fn stricter_than_original_control_bytes_in_response_headers_are_dropped() {
    let upstream = b"HTTP/1.1 200 OK\r\nETag: a\rSet-Cookie: x\r\nCache-Control: a\tb\r\n\r\n";
    let Ok(Relay::Stream { head, .. }) =
        respond(reader("GET", "/_dl/dl.discordapp.net/a"), upstream)
    else {
        panic!("expected a stream");
    };
    assert_eq!(
        String::from_utf8(head).unwrap(),
        "HTTP/1.1 200 OK\r\nCache-Control: a\tb\r\nConnection: close\r\n\r\n"
    );
    assert_eq!(
        respond(manifest(), b"HTTP/1.1 200 OK\rX: y\r\n\r\n"),
        Err(Stop::Refuse(Refusal::IncompleteResponse))
    );
}

#[test]
fn downloads_and_other_statuses_are_streamed() {
    let download = || reader("GET", "/_dl/dl.discordapp.net/a");
    let cases = [
        (
            download(),
            "206 Partial",
            "Content-Range: bytes 0-1/9\r\nContent-Length: 2\r\n",
            "Content-Range: bytes 0-1/9\r\nContent-Length: 2\r\n",
            Some(2),
        ),
        (
            download(),
            "200 OK",
            "Transfer-Encoding: chunked\r\nContent-Length: 9\r\n",
            "Transfer-Encoding: chunked\r\n",
            None,
        ),
        (download(), "200 OK", "", "", None),
        (
            manifest(),
            "304 Not Modified",
            "ETag: v\r\n",
            "ETag: v\r\n",
            Some(0),
        ),
        (
            manifest(),
            "404 No",
            "Content-Length: 3\r\n",
            "Content-Length: 3\r\n",
            Some(3),
        ),
        (
            reader("HEAD", "/distributions/a"),
            "200 OK",
            "Content-Length: 9\r\n",
            "Content-Length: 9\r\n",
            Some(0),
        ),
    ];
    for (reader, status, upstream, returned, length) in cases {
        let bytes = format!("HTTP/1.1 {status}\r\n{upstream}\r\n");
        let head = format!("HTTP/1.1 {status}\r\n{returned}Connection: close\r\n\r\n");
        let expected = Relay::Stream {
            head: head.into_bytes(),
            length,
        };
        assert_eq!(respond(reader, bytes.as_bytes()), Ok(expected), "{bytes}");
    }
    let (_, used) = download()
        .push(b"HTTP/1.1 200 OK\n\nbody")
        .unwrap()
        .unwrap();
    assert_eq!(used, 17);
}

#[test]
fn oversized_responses_close_the_connection() {
    let head = |framing: &str| format!("HTTP/1.1 200 OK\r\n{framing}\r\n\r\n").into_bytes();
    let body = vec![b'a'; BODY_LIMIT + 1];
    for framing in ["Content-Length: 4194305", "Connection: close"] {
        let mut reader = manifest();
        assert_eq!(reader.push(&head(framing)), Ok(None));
        assert!(
            matches!(reader.push(&body), Err(Stop::Close(_))),
            "{framing}"
        );
    }
    let chunked = [head("Transfer-Encoding: chunked"), b"400001\r\n".to_vec()].concat();
    assert!(matches!(respond(manifest(), &chunked), Err(Stop::Close(_))));
    let long = format!("HTTP/1.1 200 OK\r\n{}", "x".repeat(8192));
    assert!(matches!(
        respond(manifest(), long.as_bytes()),
        Err(Stop::Close(_))
    ));
}

fn decode(chunks: &[&[u8]]) -> Result<Option<Vec<u8>>, Rejected> {
    let mut decoder = Chunked::default();
    for chunk in chunks {
        if let Some((body, _)) = decoder.push(chunk)? {
            return Ok(Some(body));
        }
    }
    Ok(None)
}

const CHUNKED: &[u8] = b"5;ext=1\r\nhello\r\n0x6\r\n world\r\n0\r\nX-Sum: 1\r\n\r\n";

#[test]
fn chunked_bodies_decode_across_any_split() {
    let expected = Ok(Some(b"hello world".to_vec()));
    for cut in 0..=CHUNKED.len() {
        let (a, b) = CHUNKED.split_at(cut);
        assert_eq!(decode(&[a, b]), expected, "{cut}");
    }
    for length in 0..CHUNKED.len() {
        assert_eq!(decode(&[&CHUNKED[..length]]), Ok(None), "{length}");
    }
    let extra = [CHUNKED, b"next"].concat();
    let (_, used) = Chunked::default().push(&extra).unwrap().unwrap();
    assert_eq!(used, CHUNKED.len());
}

#[test]
fn bad_sizes_long_lines_and_oversized_bodies_are_rejected() {
    let long_size = [b"1;".as_slice(), &[b'x'; 254]].concat();
    let long_trailer = [b"0\r\n".as_slice(), &[b'x'; 2048]].concat();
    for bad in [
        b"\r\n".as_slice(),
        b"g\r\n",
        b"-1\r\n",
        b"ffffffffffffffffff\r\n",
        b"400001\r\n",
        b"1\r\nax0123456789abcde",
        &long_size,
        &long_trailer,
    ] {
        assert!(decode(&[bad]).is_err(), "{bad:?}");
    }
    // The limit covers all chunks together.
    let half = [b"200000\r\n".as_slice(), &vec![0; 0x200000], b"\r\n"].concat();
    assert!(decode(&[&half, &half, b"0\r\n\r\n"]).unwrap().is_some());
    assert!(decode(&[&half, &half, b"1\r\n"]).is_err());
}

#[test]
fn mutated_input_never_panics() {
    let request = b"GET /_dl/dl2.discordapp.net/a HTTP/1.1\r\nAccept: a\r\n\r\n";
    let response = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nab";
    let chunked = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n2\r\nab\r\n0\r\n\r\n";
    let mut random = 0x2545_f491_4f6c_dd1d_u64;
    let mut next = move |bound: usize| {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        (random % bound as u64) as usize
    };
    for seed in [CHUNKED, request, response, chunked] {
        for _ in 0..20_000 {
            let mut bytes = seed.to_vec();
            for _ in 0..=next(4) {
                let position = next(bytes.len());
                bytes[position] = next(256) as u8;
            }
            bytes.truncate(next(bytes.len() + 1));
            let _ = Chunked::default().push(&bytes);
            let _ = RequestReader::default().push(&bytes);
            let mut reader = manifest();
            let cut = next(bytes.len() + 1);
            if let Ok(None) = reader.push(&bytes[..cut])
                && let Ok(None) = reader.push(&bytes[cut..])
            {
                let _ = reader.end();
            }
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

/// Refusals captured from the original's socket. Each client closes after sending.
#[test]
fn refusals_match_the_captured_vectors() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/windows/bridge-errors.json"
    );
    let text = std::fs::read_to_string(path).expect(path);
    let root: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).expect(path);
    let mut checked = 0;
    for case in root["cases"].as_array().unwrap() {
        // A reset hides the reply, and happens because the socket closed with unread bytes.
        if case["reset"] == true {
            continue;
        }
        let name = case["name"].as_str().unwrap();
        let mut reader = RequestReader::default();
        let result = match reader.push(&base64(&case["requestB64"])) {
            Ok(Some((request, _))) => Ok(request),
            Ok(None) => reader.end(),
            Err(stop) => Err(stop),
        };
        let reply = match result {
            Ok(request) => panic!("{name}: served {request:?}"),
            Err(Stop::Refuse(refusal)) => String::from_utf8(refusal.response()).unwrap(),
            Err(Stop::Close(_)) => String::new(),
        };
        assert_eq!(reply, case["reply"], "{name}");
        checked += 1;
    }
    assert!(checked >= 30, "only {checked} cases ran");
}

#[test]
fn a_closed_request_is_taken_as_it_arrived() {
    let end = |bytes: &[u8]| {
        let mut reader = RequestReader::default();
        assert_eq!(reader.push(bytes), Ok(None));
        reader.end()
    };
    let request = end(b"GET /distributions/a HTTP/1.1\r\nAccept: a").unwrap();
    assert!(sent(&request).contains("Accept: a\r\n"));
    assert!(end(b"GET /distributions/a HTTP/1.1\r").is_ok());
    assert!(matches!(end(b""), Err(Stop::Close(_))));
}
