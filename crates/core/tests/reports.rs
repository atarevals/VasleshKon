use serde_json::Value;
use vk_core::log::Row;
use vk_core::reports::*;

/// 2026-03-01 00:02:00 local time at UTC+03:30, so the window crosses midnight.
const NOW: Clock = Clock {
    unix_seconds: 1_772_310_720,
    offset_minutes: 210,
};

fn row(time: &str, text: &str) -> Row {
    Row {
        time: time.to_owned(),
        text: text.to_owned(),
    }
}

fn json(line: &str) -> Option<JsonEntry> {
    let value: Value = serde_json::from_str(line).ok()?;
    let field = |name: &str| value[name].as_str().unwrap_or_default().to_owned();
    Some(JsonEntry {
        target: field("target"),
        timestamp: field("timestamp"),
        level: field("level"),
        message: field("message"),
    })
}

fn summary(discord: &[&str], proxy: &[Row]) -> Vec<String> {
    let logs: Vec<String> = discord.iter().map(|&log| log.to_owned()).collect();
    discord_summary("3.0.0", NOW, &logs, proxy, json)
        .split("\r\n")
        .map(str::to_owned)
        .collect()
}

/// The events of one bracketed Discord line stamped one minute before now.
fn detail(message: &str) -> Option<String> {
    let line = format!("[2026-03-01 00:01:00] {message}");
    let lines = summary(&[&line], &[]);
    lines
        .iter()
        .find_map(|l| l.strip_prefix("00:01:00 · Discord · "))
        .map(str::to_owned)
}

#[test]
fn report_carries_the_facts_and_the_last_ten_problems() {
    let antivirus = ["Defender", "Other", "Defender"].map(str::to_owned);
    let mut log = vec![row("09:00:00", "[+] fine")];
    log.extend((0..12).map(|n| row("10:00:00", &format!("[!] problem {n}"))));
    let report = connection_report(
        "3.0.0",
        NOW,
        "10.0.26100.0",
        &antivirus,
        "split2",
        "\n# Results\r\n[+] ok\n\n",
        &log,
    );
    let problems: String = (2..12)
        .map(|n| format!("\r\n10:00:00 [!] problem {n}"))
        .collect();
    assert_eq!(
        report,
        format!(
            "VasleshKon 3.0.0 connection report\r\nDate: 2026-03-01 00:02\r\n\
             Windows: 10.0.26100.0\r\nAntivirus: Defender, Other\r\nMethod: split2\r\n\r\n\
             # Results\r\n[+] ok\r\n\r\n# Recent issues{problems}"
        )
    );
    let empty = connection_report("3.0.0", NOW, "10.0", &[], "", "out", &log[..1]);
    assert!(empty.ends_with("Antivirus: \r\nMethod: settings unavailable\r\n\r\nout"));
}

#[test]
fn summary_header_says_what_is_missing() {
    assert_eq!(
        summary(&[], &[]),
        [
            "VasleshKon 3.0.0 Discord diagnostics",
            "Local time · 2026-02-28 23:57:00 +03:30 – 00:02:00",
            "Discord log missing or unreadable.",
            "No VasleshKon events for Discord updates in this time range.",
        ]
    );
    assert_eq!(
        summary(&["nothing"], &[])[2],
        "No Discord updater events in this time range."
    );
}

#[test]
fn every_message_becomes_a_fixed_phrase() {
    let cases = [
        (
            "read: os error 10054",
            "TCP connection reset (ConnectionReset)",
        ),
        (
            "Forcibly Closed by host",
            "TCP connection reset (ConnectionReset)",
        ),
        (
            "NoCurrentVersion",
            "Local version missing (NoCurrentVersion)",
        ),
        ("request timed out", "Timeout"),
        ("invalid certificate: UnknownIssuer", "Certificate event"),
        ("got HTTP/1.1 503 back", "HTTP 503"),
        ("HTTP 404", "HTTP 404"),
        ("status code: 429", "HTTP 429"),
        ("status=500", "HTTP 500"),
        ("TLS handshake", "TLS event"),
        ("Requesting manifest", "Checking for updates"),
        ("the scheduled check ended.", "Scheduled update check ended"),
        ("something ERROR", "Updater logged an error or warning"),
    ];
    for (message, expected) in cases {
        assert_eq!(detail(message).as_deref(), Some(expected), "{message}");
    }
    for quiet in ["all good", "x10054", "HTTP 200", "status 4040", "errors"] {
        assert_eq!(detail(quiet), None, "{quiet}");
    }
}

#[test]
fn nothing_private_leaves_the_logs() {
    let discord = [
        r#"{"target":"discord_updater","timestamp":"2026-02-28T20:31:00Z","level":"error","message":"C:\\Users\\Sam\\x failed for 10.1.2.3 https://dl.test/secret?token=1","user":"Sam"}"#,
        "[2026-03-01 00:01:30.1234567 +03:30] WARN C:\\Users\\Sam 192.168.1.5 sam@example.test",
    ]
    .join("\n");
    let proxy = [row(
        "00:01:45",
        "[!] updates.discord.com failed at C:\\Users\\Sam from 192.168.1.5",
    )];
    assert_eq!(
        summary(&[&discord], &proxy)[2..],
        [
            "00:01:00 · Discord · Updater logged an error or warning",
            "00:01:30 · Discord · Updater logged an error or warning",
            "00:01:45 · VasleshKon · updates.discord.com · Connection error",
        ]
    );
}

#[test]
fn only_the_last_five_minutes_count() {
    let lines: Vec<String> = [
        "2026-02-28 23:56:59", // Too old.
        "2026-02-28 23:57:00",
        "2026-03-01 00:02:00",
        "2026-03-01 00:02:01", // Later than now.
        "2026-02-30 00:00:00", // No such day.
        "2026-02-28T23:59:00", // The bracket form needs a space.
    ]
    .iter()
    .map(|stamp| format!("[{stamp}] timed out"))
    .collect();
    assert_eq!(
        summary(&[&lines.join("\n")], &[])[3..],
        [
            "23:57:00 · Discord · Timeout",
            "00:02:00 · Discord · Timeout"
        ]
    );

    // A log time later than now was yesterday's.
    let proxy = [
        row("23:58:00", "[+] updates.discord.com connected"),
        row("00:03:00", "[+] updates.discord.com connected"),
    ];
    assert_eq!(
        summary(&[], &proxy)[3..],
        ["23:58:00 · VasleshKon · updates.discord.com · Proxy connected"]
    );
}

#[test]
fn events_are_distinct_sorted_and_limited_to_thirty() {
    let line = |second: usize| format!("[2026-03-01 00:01:{second:02}] timed out");
    let mut lines: Vec<String> = (0..40).rev().map(line).collect();
    lines.push(line(39));
    let shown = summary(&[&lines.join("\n")], &[]);
    let events = &shown[3..];
    assert_eq!(events.len(), 30);
    assert_eq!(events[0], "00:01:10 · Discord · Timeout");
    assert_eq!(events[29], "00:01:39 · Discord · Timeout");

    // Only the last 400 lines of a log are read.
    let old = format!("{}\n{}", line(1), "x\n".repeat(400));
    assert_eq!(
        summary(&[&old], &[])[2],
        "No Discord updater events in this time range."
    );
}

#[test]
fn proxy_entries_keep_only_numbers_and_method_names() {
    let cases = [
        (
            "[!] stable.dl2.discordapp.net TLS attempt failed (split2) · server response · x",
            "stable.dl2.discordapp.net · TLS attempt failed · split2 · server response",
        ),
        (
            "[i] updates.discord.com TLS ClientHello 517 bytes · DNS addresses 5",
            "updates.discord.com · TLS ClientHello 517 bytes · DNS addresses 5",
        ),
        (
            "[!] updates.discord.com client stopped waiting · 2200 ms",
            "updates.discord.com · Client stopped waiting · 2200 ms",
        ),
        (
            "[!] Discord: ptb.dl2.discordapp.net dropped after connecting (oob).",
            "ptb.dl2.discordapp.net · Dropped after connecting",
        ),
        (
            "[!] Discord: canary.dl2.discordapp.net client connection failed (3 attempts).",
            "canary.dl2.discordapp.net · Client connection failed",
        ),
        (
            "[!] updates.discord.com ConnectionReset (10054)",
            "updates.discord.com · TCP connection reset",
        ),
    ];
    for (text, expected) in cases {
        let lines = summary(&[], &[row("00:01:00", text)]);
        assert_eq!(
            lines.last().unwrap(),
            &format!("00:01:00 · VasleshKon · {expected}"),
            "{text}"
        );
    }
    for other in [
        "[+] discord.com connected",
        "[+] xupdates.discord.com connected",
        "[+] updates.discord.com.evil.test connected",
        "[i] updates.discord.com waiting",
    ] {
        let lines = summary(&[], &[row("00:01:00", other)]);
        assert_eq!(lines.len(), 4, "{other}");
    }
}

#[test]
fn damaged_input_never_panics() {
    let seed = "[2026-03-01 00:01:00 +03:30] HTTP/1.1 503 é status code: 5";
    let proxy = "[!] updates.discord.com TLS attempt failed (a) · sending · é";
    for text in [seed, proxy] {
        for (at, _) in text.char_indices() {
            summary(&[&text[at..], &text[..at]], &[row("00:01:00", &text[at..])]);
            summary(&[], &[row(&text[..at], &text[..at])]);
        }
    }
}

/// The part of a report that comes from raw lines.
fn reported(output: &str) -> String {
    let report = connection_report("3.0.0", NOW, "10.0", &[], "split2", output, &[]);
    report
        .split_once("Method: split2\r\n\r\n")
        .unwrap()
        .1
        .to_owned()
}

#[test]
fn stricter_than_original_report_hides_ip_addresses() {
    for (raw, clean) in [
        ("to 203.0.113.7:443 failed", "to <ip>:443 failed"),
        ("ip=192.168.001.010.", "ip=<ip>."),
        ("from 10.0.0.1, 10.0.0.2", "from <ip>, <ip>"),
        ("[2001:db8::1]:443", "[<ip>]:443"),
        ("at 2001:DB8:0:0:8:800:200C:417A.", "at <ip>."),
        ("link fe80::1cdf:2%12 down", "link <ip> down"),
        ("error:2a00:1450::200e: reset", "error:<ip>: reset"),
        ("mapped ::ffff:203.0.113.7", "mapped <ip>"),
        ("prefix fe80:: seen", "prefix <ip> seen"),
    ] {
        assert_eq!(reported(raw), clean, "{raw}");
    }
}

#[test]
fn stricter_than_original_report_keeps_loopback_ports_and_resolvers() {
    for kept in [
        "[!] 127.0.0.1:443 could not open",
        "bridge (127.0.0.1:44380) failed",
        "[::1]:443 and ::ffff:127.0.0.1",
        "[+] Cloudflare 1.1.1.1: 23 ms",
        "Cloudflare 162.159.36.1 and Google 8.8.4.4",
        "AdGuard 94.140.14.140, Quad9 149.112.112.10 (port 9953)",
        "12:34:56 v2.7.0 1.2.3.4.5 std::io dead:beef 999.1.1.1",
    ] {
        assert_eq!(reported(kept), kept);
    }
}

#[test]
fn stricter_than_original_report_hides_profile_paths_and_user_names() {
    for (raw, clean) in [
        (
            r"Access to 'C:\Users\Sam\AppData\Local\x.log' is denied.",
            r"Access to '<user>\AppData\Local\x.log' is denied.",
        ),
        (
            r"Access to 'D:\Users\Ali Reza' is denied.",
            r"Access to '<user>' is denied.",
        ),
        (r"C:\Users\Mary Jane O'Neil\file", r"<user>\file"),
        (r"'c:/users/علی رضایی/گزارش.txt'", r"'<user>/گزارش.txt'"),
        (
            r"\\?\C:\Users\Иван\a and C:\\Users\\José\\b",
            r"\\?\<user>\a and <user>\\b",
        ),
        (r"C:\Documents and Settings\Sam\x", r"<user>\x"),
        // Without a following folder or quote the end is unknown, so the rest goes too.
        (r"open C:\Users\Sam Smith failed", r"open <user>"),
    ] {
        assert_eq!(reported(raw), clean, "{raw}");
    }
}

#[test]
fn stricter_than_original_report_hides_a_found_name_in_recent_issues() {
    let log = [
        row(
            "10:00:00",
            r"[!] Service · C:\Users\علی\service.conf is missing",
        ),
        row(
            "10:00:01",
            "[!] Service · owner علی at 198.51.100.4; علیرضا stays",
        ),
    ];
    let report = connection_report("3.0.0", NOW, "10.0", &[], "", "user: علی", &log);
    assert!(
        report.ends_with(
            "user: <user>\r\n\r\n# Recent issues\r\n\
             10:00:00 [!] Service · <user>\\service.conf is missing\r\n\
             10:00:01 [!] Service · owner <user> at <ip>; علیرضا stays"
        ),
        "{report}"
    );
    // A name that is also the marker word is not wrapped twice.
    assert_eq!(reported(r"C:\Users\user\a by USER"), r"<user>\a by <user>");
}

#[test]
fn redaction_never_panics() {
    let seed = r"é C:\Users\é'é:\ 1.2.3.4 ::1% fe80::%é \Users\ ...::::";
    for (at, _) in seed.char_indices() {
        reported(&seed[at..]);
        reported(&seed[..at]);
        reported(&format!("{}{seed}", &seed[at..]));
    }
}
