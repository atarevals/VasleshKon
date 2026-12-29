//! The connection report and the Discord summary (B-017). The caller reads the files,
//! asks the machine and owns the clipboard.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::ops::Range;

use crate::log::Row;
use crate::resolver::RESOLVERS;

const RECENT_ISSUES: usize = 10;
const DISCORD_LOG_LINES: usize = 400;
const DISCORD_EVENTS: usize = 30;
const SECOND: i64 = 1_000_000;
const MINUTE: i64 = 60 * SECOND;
const DAY: i64 = 24 * 60 * MINUTE;
const WINDOW: i64 = 5 * MINUTE;
const DISCORD_HOSTS: [&str; 4] = [
    "updates.discord.com",
    "stable.dl2.discordapp.net",
    "ptb.dl2.discordapp.net",
    "canary.dl2.discordapp.net",
];

#[derive(Clone, Copy, Debug)]
pub struct Clock {
    pub unix_seconds: i64,
    /// Local time minus UTC.
    pub offset_minutes: i32,
}

/// The report to save as UTF-8 with a BOM and to copy. `output` is the test's printed text.
/// It and the log lines are redacted. The log file itself stays as written.
pub fn connection_report(
    version: &str,
    now: Clock,
    windows: &str,
    antivirus: &[String],
    method: &str,
    output: &str,
    log: &[Row],
) -> String {
    let mut products: Vec<&str> = Vec::new();
    for name in antivirus {
        if !products.contains(&name.as_str()) {
            products.push(name);
        }
    }
    let method = if method.is_empty() {
        "settings unavailable"
    } else {
        method
    };
    let date = date_time(local(now));
    let mut raw = output.trim().replace("\r\n", "\n").replace('\n', "\r\n");
    let problems: Vec<_> = log.iter().filter(|r| r.text.starts_with("[!]")).collect();
    if !problems.is_empty() {
        raw.push_str("\r\n\r\n# Recent issues");
        for row in &problems[problems.len().saturating_sub(RECENT_ISSUES)..] {
            raw.push_str(&format!("\r\n{} {}", row.time, row.text));
        }
    }
    // Stricter than the original, which copies raw lines with addresses and user paths.
    let raw = redact(&raw);
    format!(
        "VasleshKon {version} connection report\r\nDate: {}\r\nWindows: {windows}\r\n\
         Antivirus: {}\r\nMethod: {method}\r\n\r\n{raw}",
        &date[..16],
        products.join(", "),
    )
}

/// Replaces user profile paths, the user names in them, IP addresses, and the ids of accounts,
/// network cards and the like. Loopback, ports and the addresses of the fixed DNS resolvers stay.
pub fn redact(text: &str) -> String {
    let (text, names) = redact_profiles(text);
    let text = names
        .iter()
        .fold(text, |text, name| replace_word(&text, name, "<user>"));
    redact_ipv4(&redact_ipv6(&redact_ids(&text)))
}

/// GUIDs, MAC addresses and the SIDs of accounts.
fn redact_ids(text: &str) -> String {
    let part = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == ':';
    redact_runs(text, part, "<id>", |text, run| {
        let word = text[run.clone()].trim_matches(':');
        let start = run.start + text[run].find(word)?;
        let hex = |lengths: &[usize], mark: char| {
            word.split(mark).map(str::len).eq(lengths.iter().copied())
                && word.chars().all(|c| c == mark || c.is_ascii_hexdigit())
        };
        let found = hex(&[8, 4, 4, 4, 12], '-')
            || hex(&[2; 6], '-')
            || hex(&[2; 6], ':')
            || word.starts_with("S-1-5-21-");
        found.then(|| start..start + word.len())
    })
}

/// `X:\Users\name` becomes `<user>`. Also returns the names.
fn redact_profiles(text: &str) -> (String, Vec<String>) {
    let separator = |c: char| c == '\\' || c == '/';
    let lower = text.to_ascii_lowercase();
    let mut folders: Vec<_> = ["users", "documents and settings"]
        .iter()
        .flat_map(|folder| lower.match_indices(folder))
        .collect();
    folders.sort_unstable();

    let (mut clean, mut names, mut copied) = (String::new(), Vec::new(), 0);
    for (at, folder) in folders {
        let after = &text[at + folder.len()..];
        if at < copied || !text[..at].ends_with(separator) || !after.starts_with(separator) {
            continue;
        }
        let name_start = text.len() - after.trim_start_matches(separator).len();
        let rest = &text[name_start..];
        let mut end = rest
            .find(|c| separator(c) || "\"<>|:*?\r\n".contains(c))
            .unwrap_or(rest.len());
        // A name may hold an apostrophe. Without a following folder, a quote ends it.
        if !rest[end..].starts_with(separator) {
            let quote = rest[..end].match_indices('\'').find(|&(quote, _)| {
                let next = rest[quote + 1..].chars().next();
                next.is_none_or(|c| c.is_whitespace() || ".,;)".contains(c))
            });
            end = quote.map_or(end, |(quote, _)| quote);
        }
        let name = rest[..end].trim_end();
        if name.is_empty() {
            continue;
        }
        let mut start = text[..at].trim_end_matches(separator).len();
        if let [.., drive, b':'] = text.as_bytes()[..start]
            && drive.is_ascii_alphabetic()
        {
            start -= 2;
        }
        clean.push_str(&text[copied..start.max(copied)]);
        clean.push_str("<user>");
        copied = name_start + name.len();
        names.push(name.to_owned());
    }
    clean.push_str(&text[copied..]);
    (clean, names)
}

/// The bytes of `text` that spell `word`, ignoring case.
fn spelled(text: &str, word: &str) -> Option<usize> {
    let mut chars = text.chars();
    for expected in word.chars() {
        if !chars.next()?.to_lowercase().eq(expected.to_lowercase()) {
            return None;
        }
    }
    Some(text.len() - chars.as_str().len())
}

pub(crate) fn replace_word(text: &str, word: &str, with: &str) -> String {
    let (mut clean, mut copied) = (String::new(), 0);
    for (at, _) in text.char_indices() {
        if at < copied || text[..at].chars().next_back().is_some_and(is_word) {
            continue;
        }
        let Some(length) = spelled(&text[at..], word) else {
            continue;
        };
        let end = at + length;
        let marker = text[..at].ends_with('<') && text[end..].starts_with('>');
        if !marker && !text[end..].chars().next().is_some_and(is_word) {
            clean.push_str(&text[copied..at]);
            clean.push_str(with);
            copied = end;
        }
    }
    clean.push_str(&text[copied..]);
    clean
}

fn keeps(ip: IpAddr) -> bool {
    ip.to_canonical().is_loopback()
        || RESOLVERS
            .iter()
            .any(|r| r.name.split(' ').any(|part| part.parse() == Ok(ip)))
}

/// Replaces what `find` recognizes in each run of `part` characters.
fn redact_runs(
    text: &str,
    part: impl Fn(char) -> bool,
    with: &str,
    find: impl Fn(&str, Range<usize>) -> Option<Range<usize>>,
) -> String {
    let (mut clean, mut copied, mut at) = (String::new(), 0, 0);
    while let Some(start) = text[at..].find(&part).map(|offset| at + offset) {
        at = text[start..]
            .find(|c| !part(c))
            .map_or(text.len(), |offset| start + offset);
        if let Some(found) = find(text, start..at) {
            clean.push_str(&text[copied..found.start]);
            clean.push_str(with);
            copied = found.end;
        }
    }
    clean.push_str(&text[copied..]);
    clean
}

fn redact_ipv6(text: &str) -> String {
    let part = |c: char| c.is_ascii_hexdigit() || c == ':' || c == '.';
    redact_runs(text, part, "<ip>", |text, mut run| {
        // Drop punctuation around the address, but keep a leading or trailing "::".
        let slice = |run: &Range<usize>| &text[run.clone()];
        while slice(&run).starts_with('.')
            || (slice(&run).starts_with(':') && !slice(&run).starts_with("::"))
        {
            run.start += 1;
        }
        while slice(&run).ends_with('.')
            || (slice(&run).ends_with(':') && !slice(&run).ends_with("::"))
        {
            run.end -= 1;
        }
        let ip: Ipv6Addr = slice(&run).parse().ok()?;
        // Not the tail of a word, as in `std::`.
        let joined = text[..run.start].chars().next_back().is_some_and(is_word)
            || text[run.end..].chars().next().is_some_and(is_word);
        if joined || keeps(ip.into()) {
            return None;
        }
        // A zone such as `%12` goes with the address.
        if let Some(zone) = text[run.end..].strip_prefix('%') {
            run.end = text.len() - zone.trim_start_matches(is_word).len();
        }
        Some(run)
    })
}

fn redact_ipv4(text: &str) -> String {
    let part = |c: char| c.is_ascii_digit() || c == '.';
    redact_runs(text, part, "<ip>", |text, run| {
        let trimmed = text[run.clone()].trim_matches('.');
        let start = run.start + text[run].find(trimmed)?;
        // Leading zeros are still an address, so `Ipv4Addr::from_str` is too strict.
        let mut parts = trimmed.split('.');
        let mut octets = [0; 4];
        for octet in &mut octets {
            let digits = parts.next().filter(|digits| digits.len() <= 3)?;
            *octet = digits.parse::<u8>().ok()?;
        }
        if parts.next().is_some() || keeps(Ipv4Addr::from(octets).into()) {
            return None;
        }
        Some(start..start + trimmed.len())
    })
}

/// The fields of a JSON line in a Discord log.
#[derive(Debug, Default)]
pub struct JsonEntry {
    pub target: String,
    pub timestamp: String,
    pub level: String,
    pub message: String,
}

/// Up to 30 distinct events from the last five minutes. Only fixed phrases, numbers and known
/// hosts leave the logs: never a message, a URL path or a JSON field.
///
/// `discord_logs` holds the text of each Discord log that could be read, and `json` decodes
/// one of their JSON lines.
pub fn discord_summary(
    version: &str,
    now: Clock,
    discord_logs: &[String],
    proxy_log: &[Row],
    json: impl Fn(&str) -> Option<JsonEntry>,
) -> String {
    let until = now.unix_seconds * SECOND;
    let since = until - WINDOW;
    let offset = i64::from(now.offset_minutes) * MINUTE;
    let recent = |time: i64| time >= since && time <= until;

    let mut discord = Vec::new();
    for log in discord_logs {
        let lines: Vec<_> = log.trim_start_matches('\u{feff}').lines().collect();
        for line in &lines[lines.len().saturating_sub(DISCORD_LOG_LINES)..] {
            if let Some((time, detail)) = discord_event(line, offset, &json)
                && recent(time)
            {
                discord.push((time, format!("Discord · {detail}")));
            }
        }
    }
    let proxy: Vec<_> = proxy_log
        .iter()
        .filter_map(|row| proxy_event(row, until, offset))
        .filter(|(time, _)| recent(*time))
        .collect();

    let mut lines = vec![
        format!("VasleshKon {version} Discord diagnostics"),
        format!(
            "Local time · {} {} – {}",
            date_time(since + offset),
            zone(now.offset_minutes),
            &date_time(until + offset)[11..],
        ),
    ];
    if discord_logs.is_empty() {
        lines.push("Discord log missing or unreadable.".to_owned());
    } else if discord.is_empty() {
        lines.push("No Discord updater events in this time range.".to_owned());
    }
    if proxy.is_empty() {
        lines.push("No VasleshKon events for Discord updates in this time range.".to_owned());
    }

    let mut events = [discord, proxy].concat();
    events.sort_by_cached_key(|(time, text)| (*time, text.to_lowercase()));
    events.dedup_by(|a, b| a.0 == b.0 && a.1.eq_ignore_ascii_case(&b.1));
    for (time, text) in &events[events.len().saturating_sub(DISCORD_EVENTS)..] {
        lines.push(format!("{} · {text}", &date_time(time + offset)[11..]));
    }
    lines.join("\r\n")
}

/// The time and fixed description of one line of a Discord log.
fn discord_event(
    line: &str,
    offset: i64,
    json: impl Fn(&str) -> Option<JsonEntry>,
) -> Option<(i64, String)> {
    let (time, message, is_error) = if line.starts_with('{') {
        let entry = json(line)?;
        if !entry.target.to_ascii_lowercase().contains("updater") {
            return None;
        }
        let is_error = ["WARN", "ERROR"]
            .iter()
            .any(|level| entry.level.eq_ignore_ascii_case(level));
        let time = timestamp(&entry.timestamp, offset)?;
        (time, entry.message.to_ascii_lowercase(), is_error)
    } else {
        let (stamp, body) = line.strip_prefix('[')?.split_once(']')?;
        if stamp.as_bytes().get(10) != Some(&b' ') {
            return None;
        }
        let message = body.to_ascii_lowercase();
        let is_error = ["warn", "error", "failed"]
            .iter()
            .any(|word| has_word(&message, word));
        (timestamp(stamp, offset)?, message, is_error)
    };

    let any = |words: &[&str]| words.iter().any(|word| has_word(&message, word));
    let detail = if any(&[
        "10054",
        "connectionreset",
        "connection reset",
        "forcibly closed",
    ]) {
        "TCP connection reset (ConnectionReset)".to_owned()
    } else if any(&["nocurrentversion"]) {
        "Local version missing (NoCurrentVersion)".to_owned()
    } else if any(&["timed out", "timeout error", "deadline exceeded"]) {
        "Timeout".to_owned()
    } else if any(&["certificate", "unknownissuer", "certexpired"]) {
        "Certificate event".to_owned()
    } else if let Some(code) = http_status(&message) {
        format!("HTTP {code}")
    } else if any(&["tls", "handshake"]) {
        "TLS event".to_owned()
    } else if any(&[
        "requesting manifest",
        "fetching manifest",
        "checking for updates",
    ]) {
        "Checking for updates".to_owned()
    } else if message.contains("scheduled check ended") {
        "Scheduled update check ended".to_owned()
    } else if is_error {
        "Updater logged an error or warning".to_owned()
    } else {
        return None;
    };
    Some((time, detail))
}

/// The time and fixed description of a proxy log entry about a Discord update host.
fn proxy_event(row: &Row, until: i64, offset: i64) -> Option<(i64, String)> {
    let text = row.text.as_str();
    let lower = text.to_ascii_lowercase();
    let host = update_host(&lower)?;
    let host = &text[host];

    // The log has no date, so a time later than now belongs to yesterday.
    let mut clock = row.time.split(':').map(|part| part.parse::<i64>().ok());
    let (hour, minute, second) = (clock.next()??, clock.next()??, clock.next()??);
    if hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    let now = until + offset;
    let mut time = now - now.rem_euclid(DAY) + (hour * 3600 + minute * 60 + second) * SECOND;
    if time > now {
        time -= DAY;
    }

    let has = |part: &str| lower.contains(part);
    let mut detail = if has("connectionreset") || has("10054") || has("forcibly closed") {
        Some("TCP connection reset".to_owned())
    } else if has("tls attempt failed") {
        Some("TLS attempt failed".to_owned())
    } else if has("dropped after connecting") {
        Some("Dropped after connecting".to_owned())
    } else if has("client connection failed") || has("could not get through") {
        Some("Client connection failed".to_owned())
    } else if has("connected") {
        Some("Proxy connected".to_owned())
    } else {
        text.starts_with("[!]")
            .then(|| "Connection error".to_owned())
    };

    let digits = |c: char| c.is_ascii_digit();
    let hello = capture(
        &lower,
        "tls clienthello ",
        digits,
        " bytes · dns addresses ",
    );
    let addresses = capture(&lower, " bytes · dns addresses ", digits, "");
    if let (Some(bytes), Some(count)) = (hello, addresses) {
        detail = Some(format!(
            "TLS ClientHello {} bytes · DNS addresses {}",
            &text[bytes], &text[count]
        ));
    } else if let Some(detail) = &mut detail
        && let Some(method) = capture(
            &lower,
            "tls attempt failed (",
            |c| c.is_ascii_alphanumeric(),
            ")",
        )
    {
        detail.push_str(&format!(" · {}", &text[method]));
        let phase = ["sending", "server response"]
            .iter()
            .filter_map(|phase| {
                let at = lower.find(&format!("· {phase} ·"))? + "· ".len();
                Some(at..at + phase.len())
            })
            .min_by_key(|range| range.start);
        if let Some(phase) = phase {
            detail.push_str(&format!(" · {}", &text[phase]));
        }
    } else if let Some(wait) = capture(&lower, "client stopped waiting · ", digits, " ms") {
        detail = Some(format!("Client stopped waiting · {} ms", &text[wait]));
    }

    Some((time - offset, format!("VasleshKon · {host} · {}", detail?)))
}

/// Where the first update host stands as a whole name.
fn update_host(lower: &str) -> Option<Range<usize>> {
    let joined = |c: char| is_word(c) || c == '.' || c == '-';
    lower.char_indices().find_map(|(at, _)| {
        if lower[..at].chars().next_back().is_some_and(joined) {
            return None;
        }
        let host = DISCORD_HOSTS
            .iter()
            .find(|host| lower[at..].starts_with(*host))?;
        let end = at + host.len();
        (!lower[end..].chars().next().is_some_and(joined)).then_some(at..end)
    })
}

/// The first non-empty run of `keep` characters between `before` and `after`.
fn capture(
    text: &str,
    before: &str,
    keep: impl Fn(char) -> bool,
    after: &str,
) -> Option<Range<usize>> {
    text.match_indices(before).find_map(|(at, _)| {
        let start = at + before.len();
        let length = text[start..]
            .find(|c| !keep(c))
            .unwrap_or(text.len() - start);
        let end = start + length;
        (length > 0 && text[end..].starts_with(after)).then_some(start..end)
    })
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// A regular expression's `\b` at a byte position.
fn boundary(text: &str, at: usize) -> bool {
    text[..at].chars().next_back().is_some_and(is_word)
        != text[at..].chars().next().is_some_and(is_word)
}

fn has_word(text: &str, phrase: &str) -> bool {
    text.match_indices(phrase)
        .any(|(at, _)| boundary(text, at) && boundary(text, at + phrase.len()))
}

/// A 4xx or 5xx code written after `HTTP` or `status`, in lower-case text.
fn http_status(text: &str) -> Option<&str> {
    fn code(rest: &str) -> Option<&str> {
        let valid = matches!(rest.as_bytes(), [b'4' | b'5', b, c, ..]
            if b.is_ascii_digit() && c.is_ascii_digit());
        (valid && boundary(rest, 3)).then(|| &rest[..3])
    }
    text.char_indices().find_map(|(at, _)| {
        if !boundary(text, at) {
            return None;
        }
        let rest = &text[at..];
        if let Some(rest) = rest.strip_prefix("http") {
            let rest = rest.strip_prefix(['/', ' '])?;
            let version = rest.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
            let spaced = version.trim_start();
            let after_version = (version.len() < rest.len() && spaced.len() < version.len())
                .then(|| code(spaced))
                .flatten();
            after_version.or_else(|| code(rest))
        } else {
            let rest = rest.strip_prefix("status")?;
            let rest = rest.strip_prefix(" code").unwrap_or(rest).trim_start();
            code(rest.strip_prefix([':', '=']).unwrap_or(rest).trim_start())
        }
    })
}

/// `yyyy-MM-dd HH:mm[:ss][.f][ ][Z|+hh:mm]` or with `T`, as microseconds since the epoch.
/// A time without a zone is local.
// shortcut: other forms .NET would accept are skipped, add one if a Discord log uses it.
fn timestamp(text: &str, local_offset: i64) -> Option<i64> {
    let text = text.trim();
    let number = |range: Range<usize>| -> Option<i64> {
        let digits = text.get(range)?;
        digits.bytes().all(|b| b.is_ascii_digit()).then_some(())?;
        digits.parse().ok()
    };
    let mark = |at: usize, allowed: &[u8]| {
        text.as_bytes()
            .get(at)
            .filter(|b| allowed.contains(b))
            .map(|_| ())
    };
    mark(4, b"-")?;
    mark(7, b"-")?;
    mark(10, b"T ")?;
    mark(13, b":")?;
    mark(16, b":")?;
    let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
    let (hour, minute, second) = (number(11..13)?, number(14..16)?, number(17..19)?);
    let days = days_from_civil(year, month, day);
    if civil_from_days(days) != (year, month, day) || hour > 23 || minute > 59 || second > 59 {
        return None;
    }

    let mut rest = text.get(19..)?;
    let mut fraction = 0;
    if let Some(digits) = rest.strip_prefix('.') {
        let end = digits
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(digits.len());
        if end == 0 {
            return None;
        }
        fraction = format!("{:0<6}", &digits[..end.min(6)]).parse().ok()?;
        rest = &digits[end..];
    }
    let offset = match rest.trim_start() {
        "" => local_offset,
        "Z" | "z" => 0,
        zone => {
            let sign = match zone.as_bytes().first()? {
                b'+' => 1,
                b'-' => -1,
                _ => return None,
            };
            let digits = zone[1..].replacen(':', "", 1);
            if digits.len() != 4 || !digits.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let value: i64 = digits.parse().ok()?;
            sign * (value / 100 * 60 + value % 100) * MINUTE
        }
    };
    let seconds = days * 86_400 + hour * 3600 + minute * 60 + second;
    Some(seconds * SECOND + fraction - offset)
}

/// Days since 1970-01-01 (Howard Hinnant's civil calendar algorithms).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = year - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted + 2) / 5 + 1;
    let month = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

fn local(now: Clock) -> i64 {
    now.unix_seconds * SECOND + i64::from(now.offset_minutes) * MINUTE
}

/// `yyyy-MM-dd HH:mm:ss` of microseconds that already include the zone.
fn date_time(local: i64) -> String {
    let (year, month, day) = civil_from_days(local.div_euclid(DAY));
    let seconds = local.rem_euclid(DAY) / SECOND;
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    )
}

fn zone(offset_minutes: i32) -> String {
    let sign = if offset_minutes < 0 { '-' } else { '+' };
    let minutes = offset_minutes.unsigned_abs();
    format!("{sign}{:02}:{:02}", minutes / 60, minutes % 60)
}
