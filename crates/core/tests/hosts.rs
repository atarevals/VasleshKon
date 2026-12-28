use serde_json::Value;
use vk_core::hosts::*;
use vk_core::services::Service;

const BEGIN: &str = "# >>> VasleshKon BEGIN (generated automatically - do not edit)";
const END: &str = "# <<< VasleshKon END";
const TIME: &str = "2026-01-01 00:00";
const DISCORD: [Service; 1] = [Service::Discord];

struct Case {
    name: String,
    input: Vec<u8>,
    remove_block: Vec<u8>,
    install_outside: Vec<u8>,
    outside_removed: u64,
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

fn cases() -> Vec<Case> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/windows/hosts.json"
    );
    let text = std::fs::read_to_string(path).expect(path);
    let root: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).expect(path);
    let cases: Vec<_> = root["cases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|case| Case {
            name: case["name"].as_str().unwrap().to_owned(),
            input: base64(&case["inputB64"]),
            remove_block: base64(&case["removeBlock"]["b64"]),
            install_outside: base64(&case["installOutside"]["b64"]),
            outside_removed: case["installOutside"]["removed"].as_u64().unwrap(),
        })
        .collect();
    assert!(cases.len() >= 30, "only {} cases", cases.len());
    cases
}

/// The lines that say something, whatever their endings.
fn lines(bytes: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(bytes)
        .lines()
        .map(str::trim_end)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect()
}

fn block(entries: &[&str]) -> String {
    let entries: String = entries
        .iter()
        .map(|host| format!("127.0.0.1\t{host}\r\n"))
        .collect();
    format!("{BEGIN}\r\n# Services: Discord\r\n# Installed: {TIME}\r\n{entries}{END}\r\n")
}

fn apply_discord(input: &[u8]) -> Applied {
    apply(input, &DISCORD, TIME).unwrap()
}

const DAMAGED: [&str; 3] = [
    "begin without end",
    "end without begin",
    "begin without end, then a full block",
];

/// The original turns these comments into question marks, or cuts their last character.
const MANGLED: [&str; 2] = ["UTF-8 comment with BOM", "UTF-8 comment without BOM"];

#[test]
fn stricter_than_original_non_latin_comments_stay_whole() {
    let cases = cases();
    for name in MANGLED {
        let case = cases.iter().find(|c| c.name == name).expect(name);
        let cleaned = remove(&case.input).bytes;
        assert_ne!(lines(&cleaned), lines(&case.remove_block), "{name}");
        assert!(case.input.starts_with(&cleaned), "{name}");
        assert!(
            String::from_utf8_lossy(&cleaned).contains("# سلام"),
            "{name}"
        );
    }
}

#[test]
fn removal_takes_out_what_the_original_takes_out() {
    for case in cases() {
        let name = case.name.as_str();
        if !DAMAGED.contains(&name) && !MANGLED.contains(&name) {
            assert_eq!(
                lines(&remove(&case.input).bytes),
                lines(&case.remove_block),
                "{}",
                case.name
            );
        }
    }
}

#[test]
fn stricter_than_original_removal_leaves_other_bytes_alone() {
    let mut normalized_by_original = 0;
    for case in cases() {
        let cleaned = remove(&case.input).bytes;
        if !case
            .input
            .windows(BEGIN.len())
            .any(|w| w == BEGIN.as_bytes())
        {
            assert_eq!(cleaned, case.input, "{}", case.name);
        }
        normalized_by_original += usize::from(cleaned != case.remove_block);
    }
    // The original rewrites endings and trailing lines even when there is no block.
    assert!(normalized_by_original > 5);
    assert_eq!(remove(b"a\nb").bytes, b"a\nb");
    let after = format!("a\n\r\n{}", block(&["discord.com"]));
    assert_eq!(remove(after.as_bytes()).bytes, b"a\n");
}

#[test]
fn stricter_than_original_begin_without_end_keeps_unrelated_lines() {
    for case in cases() {
        let cleaned = remove(&case.input);
        let expected: &[&str] = match case.name.as_str() {
            "begin without end" => &["10.0.0.1\ta.local", "10.0.0.2\tb.local"],
            "begin without end, then a full block" => &["10.0.0.1\ta.local"],
            "end without begin" => &["10.0.0.1\ta.local", END],
            _ => {
                assert!(!cleaned.damaged, "{}", case.name);
                continue;
            }
        };
        assert!(cleaned.damaged, "{}", case.name);
        assert_eq!(lines(&cleaned.bytes), expected, "{}", case.name);
        assert!(apply_discord(&case.input).damaged, "{}", case.name);
    }
}

const PREFIX: &str = "# VasleshKon disabled: ";

/// What `apply` leaves outside its block, without the lines it switched off.
fn live(input: &[u8]) -> Vec<String> {
    let mut inside = false;
    let mut kept = lines(&apply_discord(input).bytes);
    kept.retain(|line| {
        inside |= line == BEGIN;
        let keep = !inside && !line.starts_with(PREFIX);
        inside &= line != END;
        keep
    });
    kept
}

/// The names that stay on lines the original deletes whole.
const MIXED: [(&str, &str); 4] = [
    ("mixed line, managed name first", "127.0.0.1\tnas.local"),
    (
        "mixed line, managed name last",
        "10.0.0.1\tnas.local\tprinter.local",
    ),
    ("mixed line with comment", "10.0.0.1\tnas.local # my nas"),
    ("mixed line plus old block", "10.0.0.1\tnas.local"),
];

#[test]
fn stricter_than_original_mixed_lines_lose_only_our_name() {
    let cases = cases();
    for (name, reduced) in MIXED {
        let case = cases.iter().find(|c| c.name == name).expect(name);
        let applied = apply_discord(&case.input);
        assert_eq!(applied.disabled.len(), 1, "{name}");
        // The original line sits behind the prefix, directly above what is left of it.
        let original = String::from_utf8(applied.disabled[0].clone()).unwrap();
        let pair = format!("{PREFIX}{original}\r\n{reduced}\r\n");
        let text = String::from_utf8(applied.bytes.clone()).unwrap();
        assert!(text.contains(&pair), "{name}: {text:?}");
        assert!(applied.left.is_empty(), "{name}");
    }
}

#[test]
fn stricter_than_original_conflicting_entries_are_disabled_not_deleted() {
    let mut disabled = 0;
    for case in cases() {
        let name = case.name.as_str();
        let special = DAMAGED.contains(&name)
            || MANGLED.contains(&name)
            || MIXED.iter().any(|(mixed, _)| *mixed == name);
        if special {
            continue;
        }
        // Every line the original deletes sits behind the prefix instead.
        let applied = apply_discord(&case.input);
        assert_eq!(
            applied.disabled.len() as u64,
            case.outside_removed,
            "{name}"
        );
        assert_eq!(live(&case.input), lines(&case.install_outside), "{name}");
        for line in &applied.disabled {
            let marked = [PREFIX.as_bytes(), line].concat();
            assert!(
                applied.bytes.windows(marked.len()).any(|w| w == marked),
                "{name}"
            );
            disabled += 1;
        }
    }
    assert!(disabled >= 8, "only {disabled} lines");
}

fn removed_text(file: &str) -> (String, Vec<String>) {
    let cleaned = remove(file.as_bytes());
    let left = cleaned
        .left
        .iter()
        .map(|line| String::from_utf8_lossy(line).into_owned())
        .collect();
    (String::from_utf8(cleaned.bytes).unwrap(), left)
}

const USER_FILE: &str = "# mine\r\n10.0.0.1 nas discord.com # box\r\n0.0.0.0 discord.gg\r\n\
                         127.0.0.1 discord.com\r\n10.0.0.2 other\r\n";

fn applied_user_file() -> String {
    String::from_utf8(apply_discord(USER_FILE.as_bytes()).bytes).unwrap()
}

#[test]
fn the_file_alone_undoes_everything() {
    let applied = applied_user_file();
    let start = format!(
        "# mine\r\n{PREFIX}10.0.0.1 nas discord.com # box\r\n10.0.0.1 nas # box\r\n\
         {PREFIX}0.0.0.0 discord.gg\r\n{PREFIX}127.0.0.1 discord.com\r\n10.0.0.2 other\r\n\r\n{BEGIN}\r\n"
    );
    assert!(applied.starts_with(&start), "{applied}");
    assert_eq!(removed_text(&applied), (USER_FILE.to_owned(), Vec::new()));
}

#[test]
fn user_edits_survive_removal() {
    let applied = applied_user_file();
    // Adding, changing and deleting other lines.
    let edited = applied
        .replace("# mine\r\n", "# still mine\r\n1.2.3.4 new\r\n")
        .replace("10.0.0.2 other\r\n", "");
    let expected = USER_FILE
        .replace("# mine\r\n", "# still mine\r\n1.2.3.4 new\r\n")
        .replace("10.0.0.2 other\r\n", "");
    assert_eq!(removed_text(&edited), (expected, Vec::new()));

    // Without the block the pairs are still undone, and single-service entries too.
    let without_block = applied.split(BEGIN).next().unwrap();
    assert_eq!(
        removed_text(without_block),
        (format!("{USER_FILE}\r\n"), Vec::new())
    );
}

#[test]
fn a_changed_or_removed_reduced_line_is_left_and_reported() {
    let applied = applied_user_file();
    let marked = format!("{PREFIX}10.0.0.1 nas discord.com # box");
    for replacement in ["10.0.0.9 nas # box\r\n", ""] {
        let edited = applied.replace("\r\n10.0.0.1 nas # box\r\n", &format!("\r\n{replacement}"));
        let expected = USER_FILE.replace(
            "10.0.0.1 nas discord.com # box\r\n",
            &format!("{marked}\r\n{replacement}"),
        );
        assert_eq!(removed_text(&edited), (expected, vec![marked.clone()]));
        // Installing again neither restores nor repeats it.
        let again = apply_discord(edited.as_bytes());
        assert!(!again.changed, "{replacement:?}");
        assert_eq!(again.left, [marked.as_bytes()]);
    }
}

#[test]
fn a_prefixed_line_that_is_not_ours_is_left_and_reported() {
    for line in ["see below", "# a comment", "10.0.0.1 nas", ""] {
        let file = format!("{PREFIX}{line}\r\n10.0.0.1 x\r\n");
        let marked = format!("{PREFIX}{line}");
        assert_eq!(removed_text(&file), (file.clone(), vec![marked.clone()]));
        let applied = apply_discord(file.as_bytes());
        assert!(applied.bytes.starts_with(file.as_bytes()), "{line:?}");
        assert_eq!(applied.left, [marked.as_bytes()]);
    }
}

#[test]
fn a_new_selection_starts_from_the_users_lines() {
    let user = "10.0.0.1 nas discord.com wattpad.com\r\n0.0.0.0 www.wattpad.com discord.gg\r\n";
    let both = [Service::Discord, Service::Wattpad];
    let selections: [&[Service]; 4] = [&DISCORD, &both, &[Service::Wattpad], &DISCORD];
    let mut file = user.as_bytes().to_vec();
    for services in selections {
        let applied = apply(&file, services, TIME).unwrap();
        assert!(applied.left.is_empty(), "{services:?}");
        assert!(!apply(&applied.bytes, services, TIME).unwrap().changed);
        let cleaned = remove(&applied.bytes);
        assert_eq!(cleaned.bytes, user.as_bytes(), "{services:?}");
        file = applied.bytes;
    }
}

#[test]
fn the_block_is_the_original_one() {
    let applied = apply(b"", &[Service::Discord, Service::Wattpad], TIME).unwrap();
    let text = String::from_utf8(applied.bytes).unwrap();
    assert!(text.starts_with(&format!(
        "{BEGIN}\r\n# Services: Discord,Wattpad\r\n# Installed: {TIME}\r\n127.0.0.1\tdiscord.com\r\n"
    )));
    assert!(text.ends_with(&format!("127.0.0.1\tcovers.wattpad.com\r\n{END}\r\n")));
    let entries = Service::Discord.domains().len() + Service::Wattpad.domains().len();
    assert_eq!(text.lines().count(), entries + 4);

    // A blank line separates it, and a missing final newline stays missing.
    let block = String::from_utf8(apply_discord(b"").bytes).unwrap();
    assert_eq!(
        apply_discord(b"a\n").bytes,
        format!("a\n\r\n{block}").into_bytes()
    );
    assert_eq!(
        apply_discord(b"a").bytes,
        format!("a\r\n\r\n{}", block.trim_end()).into_bytes()
    );
}

#[test]
fn an_identical_block_changes_nothing_and_another_is_replaced_in_place() {
    let first = apply_discord(b"x\r\n").bytes;
    let mut edited = first.clone();
    edited.extend(b"y\r\n");
    let again = apply(&edited, &DISCORD, "2027-02-03 04:05").unwrap();
    assert!(!again.changed);
    assert_eq!(again.bytes, edited);

    let other = apply(&edited, &[Service::Wattpad], TIME).unwrap();
    let text = String::from_utf8(other.bytes).unwrap();
    assert!(text.starts_with(&format!("x\r\n\r\n{BEGIN}\r\n# Services: Wattpad\r\n")));
    assert!(text.ends_with(&format!("{END}\r\ny\r\n")));
}

#[test]
fn files_that_are_not_text_are_refused() {
    for input in [b"\xff\xfea\0".as_slice(), b"\xfe\xff\0a", b"\0\0\0"] {
        assert_eq!(apply(input, &DISCORD, TIME), Err(NotText));
        assert_eq!(remove(input).bytes, input);
    }
}

/// Applying and removing gives back the file as `remove` alone leaves it, which is the file
/// itself unless it already held something of ours.
fn round_trip(input: &[u8], name: &str) {
    let Ok(applied) = apply(input, &DISCORD, TIME) else {
        return;
    };
    assert_eq!(
        remove(&applied.bytes).bytes,
        remove(input).bytes,
        "{name}: {:?}",
        String::from_utf8_lossy(input)
    );
    assert!(
        !apply_discord(&applied.bytes).changed,
        "{name}: {:?}",
        String::from_utf8_lossy(input)
    );
}

#[test]
fn apply_then_remove_returns_every_fixture() {
    for case in cases() {
        round_trip(&case.input, &case.name);
    }
}

#[test]
fn apply_then_remove_returns_random_files() {
    let entries = block(&["discord.com"]);
    let pieces: [&[u8]; 18] = [
        b"\r\n",
        b"\n",
        b"\r",
        b" ",
        b"\t",
        b"#",
        b"a",
        b"discord.com",
        b"127.0.0.1\t",
        b"\xef\xbb\xbf",
        b"\xe9",
        BEGIN.as_bytes(),
        END.as_bytes(),
        b"# Services: Discord",
        entries.as_bytes(),
        b"DISCORD.GG",
        PREFIX.as_bytes(),
        b" wattpad.com",
    ];
    let mut random = 0x2545_f491_4f6c_dd1d_u64;
    let mut next = move |bound: usize| {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        (random % bound as u64) as usize
    };
    for _ in 0..30_000 {
        let mut input = Vec::new();
        for _ in 0..next(14) {
            input.extend_from_slice(pieces[next(pieces.len())]);
        }
        round_trip(&input, "random");
    }
}

#[test]
fn a_line_added_after_apply_is_the_only_difference() {
    let pool = [
        "# note",
        "10.0.0.1 nas",
        "10.0.0.2 a discord.com b",
        "0.0.0.0 discord.gg",
        "127.0.0.1 localhost",
        "",
        "::1 discord.com.",
        "10.0.0.3 cdn.discordapp.com c # d",
    ];
    let mut random = 0x9e37_79b9_7f4a_7c15_u64;
    let mut next = move |bound: usize| {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        (random % bound as u64) as usize
    };
    for _ in 0..3_000 {
        let user: Vec<&str> = (0..next(6)).map(|_| pool[next(pool.len())]).collect();
        let original: String = user.iter().map(|line| format!("{line}\r\n")).collect();
        let applied = String::from_utf8(apply_discord(original.as_bytes()).bytes).unwrap();
        // Any line boundary outside the block that does not part a disabled line from its
        // reduced line.
        let mut file: Vec<&str> = applied.split_inclusive('\n').collect();
        let block = file.iter().position(|l| l.starts_with(BEGIN)).unwrap();
        let free: Vec<usize> = (0..block)
            .filter(|&at| at == 0 || !file[at - 1].starts_with(PREFIX))
            .collect();
        if free.is_empty() {
            continue;
        }
        file.insert(free[next(free.len())], "9.9.9.9 added\r\n");
        let cleaned = String::from_utf8(remove(file.concat().as_bytes()).bytes).unwrap();
        assert_eq!(
            cleaned.matches("9.9.9.9 added\r\n").count(),
            1,
            "{applied:?}"
        );
        assert_eq!(
            cleaned.replace("9.9.9.9 added\r\n", ""),
            original,
            "{applied:?}"
        );
    }
}
