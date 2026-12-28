use std::time::Duration;

use vk_core::log::*;

fn at(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

fn entry(time: &str, text: &str) -> Row {
    Row {
        time: time.to_owned(),
        text: text.to_owned(),
    }
}

#[test]
fn problems_only_keeps_problems_and_the_startup_line() {
    assert_eq!(
        line((9, 5, 7), "[i] hello", false).as_deref(),
        Some("09:05:07 [i] hello\r\n")
    );
    for kept in ["[!] failed", "[+] VasleshKon 3.0 started"] {
        assert!(line((0, 0, 0), kept, true).is_some(), "{kept}");
    }
    for dropped in ["[+] connected", "[i] note", "[+] VasleshKonX"] {
        assert_eq!(line((0, 0, 0), dropped, true), None, "{dropped}");
    }
}

#[test]
fn repeats_are_suppressed_for_the_period() {
    let mut throttle = Throttle::default();
    assert!(throttle.allow("a", at(30), at(100)));
    assert!(!throttle.allow("a", at(30), at(129)));
    assert!(throttle.allow("b", at(30), at(129)));
    assert!(throttle.allow("a", at(30), at(130)));

    // The 513th key clears the table, so old keys may log again.
    for key in 0..510 {
        assert!(throttle.allow(&key.to_string(), at(30), at(130)));
    }
    assert!(!throttle.allow("a", at(30), at(131)));
    assert!(throttle.allow("one more", at(30), at(131)));
    assert!(throttle.allow("a", at(30), at(131)));
}

#[test]
fn rotation_keeps_whole_lines_after_the_middle() {
    assert_eq!(ROTATE_ABOVE, 524_288);
    assert_eq!(recent_half(b"aaaa\nbbbb\ncccc\ndddd\n"), "dddd\n");
    assert_eq!(recent_half(b"aaaaaaaaa\nbb\ncc\n"), "bb\ncc\n");
    assert_eq!(recent_half(b"no line break"), "");
    assert_eq!(recent_half(b""), "");
    // The middle is counted in UTF-16 units. Counting bytes would keep "ab" too.
    assert_eq!(recent_half("éééé\nab\ncd\n".as_bytes()), "cd\n");
}

#[test]
fn a_cut_or_damaged_tail_still_yields_whole_entries() {
    let text = "· 1 ms\r\n10:00:00 [+] a · b\r\nnoise\r\n10:00:01 [?] no\r\n10:00:02 [!] \r\n";
    let mut bytes = text.as_bytes()[1..].to_vec(); // Inside the first character.
    bytes.extend(b"10:00:03 [i] bad \xff\xe2\x82 byte\r\n1a:00:00 [i] x\r\n10:00:04 [i] cut \xc2");
    assert_eq!(
        rows(&bytes),
        [
            entry("10:00:00", "[+] a · b"),
            entry("10:00:03", "[i] bad \u{fffd}\u{fffd} byte"),
            entry("10:00:04", "[i] cut \u{fffd}"),
        ]
    );
    assert_eq!(rows("\u{feff}10:00:00 [i] x".as_bytes()).len(), 1);
    for cut in 0..bytes.len() {
        rows(&bytes[cut..]);
        rows(&bytes[..cut]);
    }
}

#[test]
fn the_view_shows_150_rows_and_summarizes_all_of_them() {
    let mut all = vec![entry("09:00:00", "[!] failed")];
    all.extend((0..200).map(|n| entry("10:00:00", &format!("[+] {n} Connected"))));
    all.push(entry("11:00:00", "[i] note"));

    let shown = view(&all, false);
    assert_eq!(shown.rows.len(), 150);
    assert_eq!(shown.rows[149], all[201]);
    assert_eq!(
        shown.summary,
        "Recent activity includes 200 connections and 1 issue. \
         Run a connection test if problems persist."
    );
    assert_eq!(view(&all, true).rows, [all[0].clone(), all[201].clone()]);
    assert_eq!(copy_text(&all).lines().count(), 150);
    assert_eq!(latest(&all), "11:00  note");

    let good = [entry("10:00:00", "[+] x connected")];
    assert_eq!(
        view(&good, false).summary,
        "The only recent connection succeeded."
    );
    assert_eq!(view(&good, true).rows[0].text, "[+] No issues in the log.");
    let two = [good[0].clone(), good[0].clone()];
    assert_eq!(
        view(&two, false).summary,
        "All 2 recent connections succeeded."
    );
    let started = [entry("10:00:00", "[+] VasleshKon started")];
    assert_eq!(view(&started, false).summary, "No connections yet.");
    let empty = view(&[], false);
    assert_eq!(empty.rows[0].text, "[i] No entries yet.");
    assert_eq!(
        empty.summary,
        "Connections will appear here as the proxy runs."
    );
    assert_eq!(latest(&[]), "No entries yet");
}

#[test]
fn stricter_than_original_copied_log_is_masked() {
    let all = [
        entry(
            "10:00:00",
            r"[!] Service · C:\Users\Ali Reza\x.log from 203.0.113.7:443",
        ),
        entry(
            "10:00:01",
            "[i] Ali Reza on 127.0.0.1:443 via Google 8.8.8.8",
        ),
    ];
    assert_eq!(
        copy_text(&all),
        "10:00:00 [!] Service · <user>\\x.log from <ip>:443\r\n\
         10:00:01 [i] <user> on 127.0.0.1:443 via Google 8.8.8.8"
    );
}
