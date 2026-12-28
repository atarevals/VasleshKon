use serde_json::Value;
use vk_core::profiles::*;
use vk_core::status::UPDATE_BRIDGE_PORT;

type Content = Option<Vec<u8>>;

const URL_LINE: &str = "new_update_endpoint = \"http://127.0.0.1:44380/\"\n";

fn cases(fixture: &str) -> Vec<Value> {
    let path = format!(
        "{}/../../tests/fixtures/windows/{fixture}.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(&path).expect(&path);
    let root: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).expect(&path);
    root["cases"].as_array().unwrap().clone()
}

fn named<'a>(cases: &'a [Value], name: &str) -> &'a Value {
    cases.iter().find(|case| case["name"] == name).expect(name)
}

fn base64(value: &Value) -> Content {
    let mut out = Vec::new();
    let (mut bits, mut held) = (0u32, 0);
    for byte in value.as_str()?.bytes().filter(|&b| b != b'=') {
        let digit = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            _ => 63,
        };
        bits = bits << 6 | u32::from(digit);
        held += 6;
        if held >= 8 {
            held -= 8;
            out.push((bits >> held) as u8);
        }
    }
    Some(out)
}

/// The file after the caller did what the edit says. A refusal leaves it alone.
fn after(content: &Content, result: &Result<Edit, Refused>) -> Content {
    match result.as_ref().map(|edit| &edit.write) {
        Ok(Write::Replace(bytes)) => Some(bytes.clone()),
        Ok(Write::Delete) => None,
        Ok(Write::Keep) | Err(_) => content.clone(),
    }
}

fn text(content: &Content) -> &str {
    std::str::from_utf8(content.as_deref().unwrap_or_default()).unwrap()
}

#[test]
fn the_endpoint_is_the_bridge_port() {
    assert_eq!(
        BRIDGE_URL,
        format!("http://127.0.0.1:{UPDATE_BRIDGE_PORT}/")
    );
}

// --- launcher_settings.toml against the fixture ---

const MODES: [&str; 3] = ["bridgeOn", "bridgeOff", "addEndpoint"];

const TOML_OTHER_PORT: [(&str, &str); 2] = [
    ("other local port, same prefix", "bridgeOn"),
    ("other local port, same prefix", "bridgeOff"),
];
const TOML_QUOTED_KEY: [(&str, &str); 2] =
    [("quoted key", "bridgeOn"), ("quoted key", "addEndpoint")];
const TOML_IN_PLACE: [(&str, &str); 1] = [("default URL after other keys", "bridgeOn")];
const TOML_TOP_LEVEL: [(&str, &str); 4] = [
    ("key inside a table", "bridgeOn"),
    ("key inside a table", "addEndpoint"),
    ("custom key inside a table", "bridgeOn"),
    ("custom key inside a table", "addEndpoint"),
];
const TOML_EVERY_LINE: [(&str, &str); 1] = [("managed twice", "bridgeOff")];

fn run_toml(content: &Content, mode: &str) -> Content {
    let none = Record::default();
    let result = match mode {
        "bridgeOn" => launcher_toml(content.as_deref(), true, &none),
        "bridgeOff" => launcher_toml(content.as_deref(), false, &none),
        _ => add_launcher_endpoint(content.as_deref(), &none),
    };
    after(content, &result)
}

fn toml_case(name: &str, mode: &str) -> (Content, Content) {
    let all = cases("launcher-toml");
    let input = base64(&named(&all, name)["inputB64"]);
    let ours = run_toml(&input, mode);
    (input, ours)
}

#[test]
fn launcher_toml_matches_the_original_except_where_named() {
    let mut differing = Vec::new();
    for case in cases("launcher-toml") {
        let name = case["name"].as_str().unwrap().to_owned();
        let input = base64(&case["inputB64"]);
        for mode in MODES {
            let expected = match case[mode]["b64"].as_str() {
                None => input.clone(),
                // The original deletes a file it would leave empty.
                Some("") => None,
                Some(_) => base64(&case[mode]["b64"]),
            };
            if run_toml(&input, mode) != expected {
                differing.push((name.clone(), mode));
            }
        }
    }
    let mut named: Vec<(String, &str)> = TOML_QUOTED_KEY
        .iter()
        .chain(&TOML_IN_PLACE)
        .chain(&TOML_TOP_LEVEL)
        .chain(&TOML_EVERY_LINE)
        .chain(&TOML_OTHER_PORT)
        .map(|&(name, mode)| (name.to_owned(), mode))
        .collect();
    named.sort();
    differing.sort();
    assert_eq!(differing, named);
}

#[test]
fn stricter_than_original_another_port_is_not_ours() {
    for (name, mode) in TOML_OTHER_PORT {
        let (input, ours) = toml_case(name, mode);
        assert_eq!(ours, input, "{name} {mode}");
    }
}

// --- which endpoints are ours, in both files ---

const LEFTOVERS: [&str; 5] = [
    "http://127.0.0.1:44380",
    "http://127.0.0.1:44380/old/",
    "http://127.0.0.1:44380/api/updates?channel=stable",
    "HTTP://127.0.0.1:44380/",
    "http://127.0.0.1:44380?x",
];
const NOT_OURS: [&str; 5] = [
    "http://127.0.0.1:443801/",
    "https://127.0.0.1:44380/",
    "http://localhost:44380/",
    "http://127.0.0.1:44380.example.test/",
    "http://user@127.0.0.1:44380/",
];

fn json_with(url: &str) -> Content {
    Some(format!("{{\"NEW_UPDATE_ENDPOINT\":\"{url}\"}}").into_bytes())
}

fn toml_with(url: &str) -> Content {
    Some(format!("new_update_endpoint = \"{url}\"\ntheme = 1\n").into_bytes())
}

fn endpoint(content: &Content) -> Option<Value> {
    value_of(content, "NEW_UPDATE_ENDPOINT")
}

#[test]
fn a_leftover_on_our_port_is_canonicalised_or_removed() {
    let none = Record::default();
    for url in LEFTOVERS {
        let input = json_with(url);
        let on = settings_json(input.as_deref(), true, &none);
        let content = after(&input, &on);
        assert_eq!(endpoint(&content), Some(BRIDGE_URL.into()), "{url}");
        // Turning it off again must not bring the leftover back.
        let back = restore_settings_json(content.as_deref(), &on.unwrap().record);
        assert_eq!(endpoint(&after(&content, &back)), None, "{url}");
        for result in [
            settings_json(input.as_deref(), false, &none),
            restore_settings_json(input.as_deref(), &none),
        ] {
            assert_eq!(endpoint(&after(&input, &result)), None, "{url}");
        }

        let input = toml_with(url);
        let on = launcher_toml(input.as_deref(), true, &none);
        let content = after(&input, &on);
        assert_eq!(text(&content), format!("{URL_LINE}theme = 1\n"), "{url}");
        let off = launcher_toml(content.as_deref(), false, &on.unwrap().record);
        assert_eq!(text(&after(&content, &off)), "theme = 1\n", "{url}");
        let off = launcher_toml(input.as_deref(), false, &none);
        assert_eq!(text(&after(&input, &off)), "theme = 1\n", "{url}");
    }
    // A file that held nothing else goes.
    let only = Some(b"new_update_endpoint = \"http://127.0.0.1:44380/old/\"\n".to_vec());
    let on = launcher_toml(only.as_deref(), true, &none);
    let content = after(&only, &on);
    let off = launcher_toml(content.as_deref(), false, &on.unwrap().record);
    assert_eq!(off.unwrap().write, Write::Delete);
}

#[test]
fn any_other_address_stays_the_users() {
    let none = Record::default();
    for url in NOT_OURS {
        let input = json_with(url);
        for result in [
            settings_json(input.as_deref(), true, &none),
            settings_json(input.as_deref(), false, &none),
            restore_settings_json(input.as_deref(), &none),
        ] {
            let kept = endpoint(&after(&input, &result));
            assert_eq!(kept, Some(url.into()), "{url}");
        }

        let input = toml_with(url);
        for bridge in [true, false] {
            let edit = launcher_toml(input.as_deref(), bridge, &none).unwrap();
            assert_eq!(edit.write, Write::Keep, "{url}");
        }
    }
}

#[test]
fn a_reshaped_endpoint_still_gives_the_user_value_back() {
    let none = Record::default();
    let theirs = "https://updates.discord.com/";
    for url in LEFTOVERS {
        // We replace the default, then something rewrites our address.
        let input = json_with(theirs);
        let record = settings_json(input.as_deref(), true, &none).unwrap().record;
        let reshaped = json_with(url);
        for result in [
            settings_json(reshaped.as_deref(), false, &record),
            restore_settings_json(reshaped.as_deref(), &record),
        ] {
            let now = endpoint(&after(&reshaped, &result));
            assert_eq!(now, Some(theirs.into()), "{url}");
        }
        let on = settings_json(reshaped.as_deref(), true, &record).unwrap();
        let content = after(&reshaped, &Ok(on.clone()));
        let back = restore_settings_json(content.as_deref(), &on.record);
        assert_eq!(endpoint(&after(&content, &back)), Some(theirs.into()));

        let input = toml_with(theirs);
        let record = launcher_toml(input.as_deref(), true, &none).unwrap().record;
        let reshaped = toml_with(url);
        let off = launcher_toml(reshaped.as_deref(), false, &record);
        assert_eq!(after(&reshaped, &off), input, "{url}");
    }
}

#[test]
fn stricter_than_original_quoted_key_is_never_duplicated() {
    for (name, mode) in TOML_QUOTED_KEY {
        let (input, ours) = toml_case(name, mode);
        assert_eq!(ours, input, "{name} {mode}");
    }
}

#[test]
fn stricter_than_original_default_url_is_replaced_where_it_is() {
    for (name, mode) in TOML_IN_PLACE {
        let (_, ours) = toml_case(name, mode);
        assert_eq!(
            text(&ours),
            "theme = \"dark\"\r\nnew_update_endpoint = \"http://127.0.0.1:44380/\"\r\nlevel = 2\r\n"
        );
    }
}

#[test]
fn stricter_than_original_only_top_level_keys_count() {
    for (name, mode) in TOML_TOP_LEVEL {
        let (input, ours) = toml_case(name, mode);
        assert_eq!(
            text(&ours),
            format!("{URL_LINE}{}", text(&input)),
            "{name} {mode}"
        );
    }
}

#[test]
fn stricter_than_original_every_line_of_ours_is_removed() {
    for (name, mode) in TOML_EVERY_LINE {
        assert_eq!(toml_case(name, mode).1, None, "{name}");
    }
}

#[test]
fn toml_strings_and_arrays_cannot_hide_or_fake_the_key() {
    let lines = concat!(
        "note = \"\"\"\nnew_update_endpoint = \"http://127.0.0.1:44380/\"\n[not a table]\n\"\"\"\n",
        "list = [\n  \"]\", # ]\n  [1],\n]\n",
        "path = 'C:\\'\n",
    );
    let input = Some(lines.as_bytes().to_vec());
    let on = launcher_toml(input.as_deref(), true, &Record::default());
    assert_eq!(text(&after(&input, &on)), format!("{URL_LINE}{lines}"));
    let off = launcher_toml(input.as_deref(), false, &Record::default()).unwrap();
    assert_eq!(off.write, Write::Keep);

    for bad in [
        "a = \"open\n",
        "a = [1,\n",
        "a = ]\n",
        "just words\n",
        "a =\n",
    ] {
        assert!(
            launcher_toml(Some(bad.as_bytes()), true, &Record::default()).is_err(),
            "{bad:?}"
        );
    }
}

// --- settings.json against the fixture ---

const JSON_REMOVES_WHAT_IT_CREATED: [&str; 3] = [
    "missing file, bridge on",
    "missing file, bridge off creates it",
    "empty file",
];
const JSON_GIVES_BACK: [&str; 3] = [
    "default URL",
    "default URL without slash, other case",
    "null URL",
];
const JSON_USER_DEADLINE: [(&str, &str); 8] = [
    ("own deadline, default URL", "20000"),
    ("own deadline on a bridge URL is taken over", "20000"),
    ("own deadline on a bridge URL, then bridge off", "20000"),
    ("deadline changed after setup", "30000"),
    ("deadline changed after setup, then restore", "30000"),
    ("zero deadline", "0"),
    ("negative deadline", "-1"),
    ("marker as the string false", "20000"),
];
const JSON_DEEP: [&str; 1] = ["nesting deeper than ten"];
const JSON_NOT_AN_OBJECT: [&str; 2] = ["top-level array", "top-level string"];
/// Refusing to write is the caller's job, so these say nothing about pure edits.
const JSON_READ_ONLY: [&str; 2] = ["read-only file", "read-only managed file, restore"];

struct Step {
    op: String,
    result: Option<Result<Edit, Refused>>,
    content: Content,
    original: Content,
}

/// Runs a fixture case, carrying the record from step to step.
fn replay(case: &Value) -> Vec<Step> {
    let mut content = base64(&case["inputB64"]);
    let mut record = Record::default();
    let mut steps = Vec::new();
    for step in case["steps"].as_array().unwrap() {
        let op = step["op"].as_str().unwrap();
        let result = match op {
            "on" => Some(settings_json(content.as_deref(), true, &record)),
            "off" => Some(settings_json(content.as_deref(), false, &record)),
            "restore" => Some(restore_settings_json(content.as_deref(), &record)),
            _ => None,
        };
        match &result {
            Some(result) => {
                content = after(&content, result);
                if let Ok(edit) = result {
                    record = edit.record.clone();
                }
            }
            None => content = Some(op.strip_prefix("edit:").expect(op).as_bytes().to_vec()),
        }
        steps.push(Step {
            op: op.into(),
            result,
            content: content.clone(),
            original: base64(&step["b64"]),
        });
    }
    steps
}

/// What Discord would read: the object, whatever its layout, or else the raw text.
fn meaning(content: &Content) -> Option<Result<Value, String>> {
    let text = String::from_utf8_lossy(content.as_deref()?).into_owned();
    Some(serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|_| text.clone()))
}

fn value_of(content: &Content, key: &str) -> Option<Value> {
    meaning(content)?.ok()?.get(key).cloned()
}

#[test]
fn settings_json_matches_the_original_except_where_named() {
    let mut differing = Vec::new();
    for case in cases("discord-settings") {
        let name = case["name"].as_str().unwrap().to_owned();
        if JSON_READ_ONLY.contains(&name.as_str()) {
            assert_eq!(case["readOnly"], true);
            continue;
        }
        assert_eq!(case["readOnly"], false, "{name}");
        if replay(&case)
            .iter()
            .any(|step| meaning(&step.content) != meaning(&step.original))
        {
            differing.push(name);
        }
    }
    let mut named: Vec<&str> = JSON_REMOVES_WHAT_IT_CREATED
        .iter()
        .chain(&JSON_GIVES_BACK)
        .chain(JSON_USER_DEADLINE.iter().map(|(name, _)| name))
        .chain(&JSON_DEEP)
        .chain(&JSON_NOT_AN_OBJECT)
        .copied()
        .collect();
    named.sort_unstable();
    differing.sort_unstable();
    assert_eq!(differing, named);
}

fn ends_as_it_began(names: &[&str]) {
    let all = cases("discord-settings");
    for name in names {
        let case = named(&all, name);
        let steps = replay(case);
        let last = steps.last().unwrap();
        assert_eq!(last.op, "restore", "{name}");
        assert_eq!(last.content, base64(&case["inputB64"]), "{name}");
    }
}

#[test]
fn stricter_than_original_restore_removes_the_file_it_created() {
    ends_as_it_began(&JSON_REMOVES_WHAT_IT_CREATED);
}

#[test]
fn stricter_than_original_restore_gives_back_the_replaced_value() {
    ends_as_it_began(&JSON_GIVES_BACK);
}

#[test]
fn stricter_than_original_user_deadline_is_never_claimed() {
    let all = cases("discord-settings");
    for (name, deadline) in JSON_USER_DEADLINE {
        let deadline: Value = serde_json::from_str(deadline).unwrap();
        let case = named(&all, name);
        let mut theirs = value_of(
            &base64(&case["inputB64"]),
            "DESKTOP_TTI_UPDATE_CHECK_DEADLINE_MS",
        ) == Some(deadline.clone());
        for step in replay(case) {
            // From the outside edit on, for the cases where the user changes it later.
            theirs |= step.result.is_none();
            if theirs {
                assert_eq!(
                    value_of(&step.content, "DESKTOP_TTI_UPDATE_CHECK_DEADLINE_MS"),
                    Some(deadline.clone()),
                    "{name} {}",
                    step.op
                );
            }
        }
        assert!(theirs, "{name}");
    }
}

#[test]
fn stricter_than_original_deep_values_are_preserved() {
    let all = cases("discord-settings");
    for name in JSON_DEEP {
        let case = named(&all, name);
        let input = base64(&case["inputB64"]);
        let inner = &text(&input)[1..];
        let steps = replay(case);
        assert!(text(&steps[0].content).ends_with(inner), "{name}");
    }
    ends_as_it_began(&JSON_DEEP);
}

#[test]
fn stricter_than_original_a_non_object_is_left_alone() {
    let all = cases("discord-settings");
    for name in JSON_NOT_AN_OBJECT {
        let case = named(&all, name);
        for step in replay(case) {
            assert!(step.result.unwrap().is_err(), "{name} {}", step.op);
            assert_eq!(step.content, base64(&case["inputB64"]), "{name}");
        }
    }
}

#[test]
fn only_our_bytes_change() {
    // BOM, CRLF, odd spacing, number formats, depth and bytes that are not UTF-8.
    let input: &[u8] = b"\xef\xbb\xbf{\r\n  \"z\" : 1.50e+3,\r\n\t\"name\":\"caf\xe9\",\"deep\":[[[[[[[[[[[[{}]]]]]]]]]]]]\r\n}\r\n";
    let on = settings_json(Some(input), true, &Record::default()).unwrap();
    let Write::Replace(out) = &on.write else {
        panic!("nothing written");
    };
    let ours = b"\"VasleshKon_MANAGED_UPDATE\":true,\"DESKTOP_TTI_UPDATE_CHECK_DEADLINE_MS\":8000,\"NEW_UPDATE_ENDPOINT\":\"http://127.0.0.1:44380/\",";
    let at = input.windows(3).position(|w| w == b"\"z\"").unwrap();
    assert_eq!(*out, [&input[..at], &ours[..], &input[at..]].concat());

    let back = restore_settings_json(Some(out), &on.record).unwrap();
    assert_eq!(back.write, Write::Replace(input.to_vec()));
}

#[test]
fn damaged_and_ambiguous_files_are_refused_with_a_reason() {
    let none = Record::default();
    let deep = format!("{{\"a\":{}{}}}", "[".repeat(5000), "]".repeat(5000));
    let bad: [&[u8]; 9] = [
        br#"{"a":1,}"#,
        br#"{"a":{]}"#,
        br#"{"a":1}x"#,
        br#"{"a":tru}"#,
        br#"{"NEW_UPDATE_ENDPOINT":"a","NEW_UPDATE_ENDPOINT":"b"}"#,
        br#"{"NEW_UPDATE_ENDPOINT":"a","NEW_UPDATE_\u0045NDPOINT":"b"}"#,
        b"{\"a\":\"line\nbreak\"}",
        b"\xff\xfe{\0}\0",
        deep.as_bytes(),
    ];
    for input in bad {
        let refused = settings_json(Some(input), true, &none).unwrap_err();
        assert!(!refused.0.is_empty());
        assert!(restore_settings_json(Some(input), &none).is_err());
    }
    let huge = vec![b' '; (1 << 20) + 1];
    assert!(settings_json(Some(&huge), true, &none).is_err());
    assert!(launcher_toml(Some(&huge), true, &none).is_err());
    assert!(launcher_toml(Some(b"\xff\xfea\0=\x001\0"), true, &none).is_err());
}

#[test]
fn a_stale_record_never_overrides_the_user() {
    let first = settings_json(Some(b"{}"), true, &Record::default()).unwrap();
    let theirs: &[u8] =
        br#"{"NEW_UPDATE_ENDPOINT":"https://mine.test/","DESKTOP_TTI_UPDATE_CHECK_DEADLINE_MS":1}"#;
    for result in [
        settings_json(Some(theirs), true, &first.record),
        settings_json(Some(theirs), false, &first.record),
        restore_settings_json(Some(theirs), &first.record),
    ] {
        assert_eq!(result.unwrap().write, Write::Keep);
    }
}

// --- Properties on random files ---

struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit as u64) as usize
    }

    fn pick<'a>(&mut self, from: &[&'a str]) -> &'a str {
        from[self.below(from.len())]
    }
}

/// A valid object holding none of the values that are ours by sight.
fn random_json(random: &mut Random) -> Content {
    let members: [(&str, &[&str]); 6] = [
        ("theme", &["\"dark\"", "[1, {\"a\": []}]", "1.0E-2"]),
        ("a b", &["null", "\"\\\"}\"", "{ }"]),
        ("x", &["true", "\"caf\u{e9}\""]),
        (
            "NEW_UPDATE_ENDPOINT",
            &[
                "\"https://mine.test/\"",
                "\"https://updates.discord.com\"",
                "null",
                "\"\"",
                "5",
            ],
        ),
        (
            "DESKTOP_TTI_UPDATE_CHECK_DEADLINE_MS",
            &["20000", "0", "\"soon\"", "8000"],
        ),
        ("VasleshKon_MANAGED_UPDATE", &["false", "\"false\""]),
    ];
    match random.below(12) {
        0 => return None,
        1 => return Some(random.pick(&["", " ", "\r\n", "\u{feff}"]).into()),
        _ => {}
    }
    let space = [" ", "", "\r\n  ", "\n\t"];
    let mut parts = Vec::new();
    for (key, values) in members {
        if random.below(2) == 0 {
            let at = random.below(parts.len() + 1);
            let part = format!(
                "{}\"{key}\"{}:{}{}{}",
                random.pick(&space),
                random.pick(&space),
                random.pick(&space),
                random.pick(values),
                random.pick(&space)
            );
            parts.insert(at, part);
        }
    }
    let body = if parts.is_empty() {
        random.pick(&space).into()
    } else {
        parts.join(",")
    };
    let bom = random.pick(&["", "\u{feff}"]);
    let end = random.pick(&space);
    Some(format!("{bom}{{{body}}}{end}").into_bytes())
}

/// A valid file without a top-level line of ours.
fn random_toml(random: &mut Random) -> Content {
    if random.below(10) == 0 {
        return None;
    }
    let mut lines = Vec::new();
    for _ in 0..random.below(5) {
        lines.push(random.pick(&[
            "",
            "# new_update_endpoint = \"x\"",
            "theme = \"dark\"",
            "list = [1,\n2]",
            "text = '''\nnew_update_endpoint = 1\n'''",
            "new_update_endpoint_v2 = 'y'",
        ]));
    }
    if random.below(2) == 0 {
        let at = random.below(lines.len() + 1);
        lines.insert(
            at,
            random.pick(&[
                "new_update_endpoint = \"https://updates.discord.com/\" # mine",
                "  new_update_endpoint='https://updates.discord.com'",
                "\"new_update_endpoint\" = \"https://mine.test/\"",
            ]),
        );
    }
    if random.below(2) == 0 {
        lines.push("[table]\nnew_update_endpoint = \"http://127.0.0.1:44380/\"");
    }
    let newline = random.pick(&["\n", "\r\n"]);
    let mut text = random.pick(&["", "\u{feff}"]).to_owned() + &lines.join(newline);
    text += random.pick(&["", newline]);
    Some(text.into_bytes())
}

type Apply = fn(Option<&[u8]>, bool, &Record) -> Result<Edit, Refused>;
type Restore = fn(Option<&[u8]>, &Record) -> Result<Edit, Refused>;

/// Applies random bridge states, checks each is stable, then restores.
fn cycle(random: &mut Random, input: Content, apply: Apply, restore: Restore) {
    let mut content = input.clone();
    let mut record = Record::default();
    let mut history = Vec::new();
    for _ in 0..1 + random.below(4) {
        let bridge = random.below(2) == 0;
        history.push(bridge);
        let first = apply(content.as_deref(), bridge, &record).unwrap();
        content = after(&content, &Ok(first.clone()));
        let again = apply(content.as_deref(), bridge, &first.record).unwrap();
        assert_eq!(again.write, Write::Keep, "{history:?} {input:?}");
        assert_eq!(again.record, first.record, "{history:?} {input:?}");
        record = first.record;
    }
    let result = restore(content.as_deref(), &record);
    assert_eq!(after(&content, &result), input, "{history:?} {content:?}");
    assert!(result.is_ok());
}

#[test]
fn apply_then_restore_gives_back_the_original_bytes() {
    let mut random = Random(0x9e37_79b9_7f4a_7c15);
    for _ in 0..3000 {
        let input = random_json(&mut random);
        cycle(&mut random, input, settings_json, restore_settings_json);
        let input = random_toml(&mut random);
        cycle(&mut random, input, launcher_toml, |content, record| {
            launcher_toml(content, false, record)
        });
    }
    // Every captured input that holds nothing of ours, both ways.
    for case in cases("launcher-toml") {
        let input = base64(&case["inputB64"]);
        let off = launcher_toml(input.as_deref(), false, &Record::default());
        if after(&input, &off) == input
            && let Ok(on) = launcher_toml(input.as_deref(), true, &Record::default())
        {
            let content = after(&input, &Ok(on.clone()));
            let back = launcher_toml(content.as_deref(), false, &on.record);
            assert_eq!(after(&content, &back), input, "{}", case["name"]);
        }
    }
    for case in cases("discord-settings") {
        let input = base64(&case["inputB64"]);
        let restored = restore_settings_json(input.as_deref(), &Record::default());
        if after(&input, &restored) != input {
            continue;
        }
        for bridge in [true, false] {
            if let Ok(on) = settings_json(input.as_deref(), bridge, &Record::default()) {
                let content = after(&input, &Ok(on.clone()));
                let back = restore_settings_json(content.as_deref(), &on.record);
                assert_eq!(after(&content, &back), input, "{} {bridge}", case["name"]);
            }
        }
    }
}

#[test]
fn mutated_files_never_panic() {
    let samples: [&[u8]; 3] = [
        b"\xef\xbb\xbf{\"a\":{\"b\":[1,\"\\u0041\"]},\"NEW_UPDATE_ENDPOINT\":\"https://updates.discord.com/\"}",
        b"# c\n\"new_update_endpoint\".x = \"\"\"a\"\"\"\n[t]\nk=[\n'v']\n",
        b"new_update_endpoint = \"http://127.0.0.1:44380/\"\r\n",
    ];
    let run = |input: &[u8]| {
        let mut record = Record::default();
        record.changes.push(Change {
            key: "NEW_UPDATE_ENDPOINT".into(),
            before: Some(b"\"".to_vec()),
            after: b"\"".to_vec(),
        });
        for bridge in [true, false] {
            let _ = settings_json(Some(input), bridge, &record);
            let _ = launcher_toml(Some(input), bridge, &record);
        }
        let _ = restore_settings_json(Some(input), &record);
        let _ = add_launcher_endpoint(Some(input), &record);
    };
    for sample in samples {
        for index in 0..sample.len() {
            run(&sample[..index]);
            let mut damaged = sample.to_vec();
            for value in 0..=u8::MAX {
                damaged[index] = value;
                run(&damaged);
            }
        }
    }
}
