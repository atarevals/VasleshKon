//! The shared log (B-018). The caller owns the file and the clock.

use std::collections::HashMap;
use std::time::Duration;

use crate::reports::redact;

/// A larger file is cut to its recent half before the next line is appended.
pub const ROTATE_ABOVE: u64 = 512 * 1024;
/// How much of the end of the file the log view and reports read.
pub const TAIL_BYTES: usize = 64 * 1024;
/// How much is read first for the latest entry alone.
pub const LAST_TAIL_BYTES: usize = 2 * 1024;
const VIEW_ROWS: usize = 150;
const THROTTLE_KEYS: usize = 512;
const STARTUP: &str = "[+] VasleshKon ";

/// The text to append, or `None` when problems-only drops it. The startup line always stays.
pub fn line(
    (hour, minute, second): (u8, u8, u8),
    message: &str,
    problems_only: bool,
) -> Option<String> {
    if problems_only && !message.starts_with("[!]") && !message.starts_with(STARTUP) {
        return None;
    }
    Some(format!("{hour:02}:{minute:02}:{second:02} {message}\r\n"))
}

/// Suppresses repeats of a message for a period.
#[derive(Debug, Default)]
pub struct Throttle {
    last: HashMap<String, Duration>,
}

impl Throttle {
    pub fn allow(&mut self, key: &str, period: Duration, now: Duration) -> bool {
        if let Some(&last) = self.last.get(key)
            && now.saturating_sub(last) < period
        {
            return false;
        }
        if self.last.len() >= THROTTLE_KEYS {
            self.last.clear();
        }
        self.last.insert(key.to_owned(), now);
        true
    }
}

/// The lines that survive rotation: those after the first line break past the middle.
pub fn recent_half(contents: &[u8]) -> String {
    let text = String::from_utf8_lossy(contents);
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    // The original counts UTF-16 units.
    let half = text.encode_utf16().count() / 2;
    let mut units = 0;
    for (at, character) in text.char_indices() {
        if character == '\n' && units >= half && units > 0 {
            return text[at + 1..].to_owned();
        }
        units += character.len_utf16();
    }
    String::new()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// `HH:mm:ss`, or empty for a placeholder.
    pub time: String,
    /// Starts with `[+]`, `[i]` or `[!]`.
    pub text: String,
}

fn row(line: &str) -> Option<Row> {
    let (time, text) = line.split_at_checked(8)?;
    let clock = time.bytes().enumerate().all(|(at, b)| match at {
        2 | 5 => b == b':',
        _ => b.is_ascii_digit(),
    });
    let text = text.strip_prefix(' ')?;
    let marked = ["[+] ", "[i] ", "[!] "]
        .iter()
        .any(|marker| text.len() > marker.len() && text.starts_with(marker));
    (clock && marked).then(|| Row {
        time: time.to_owned(),
        text: text.to_owned(),
    })
}

/// The entries in the end of the file. The cut may fall inside a line or a character.
pub fn rows(tail: &[u8]) -> Vec<Row> {
    let text = String::from_utf8_lossy(tail);
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    text.lines().filter_map(row).collect()
}

#[derive(Debug, PartialEq, Eq)]
pub struct View {
    pub rows: Vec<Row>,
    pub summary: String,
}

fn counted(count: usize, noun: &str) -> String {
    let plural = if count == 1 { "" } else { "s" };
    format!("{count} {noun}{plural}")
}

/// What the log page shows. "Issues only" hides successes but keeps information lines.
pub fn view(all: &[Row], issues_only: bool) -> View {
    let problems = all.iter().filter(|r| r.text.starts_with("[!]")).count();
    let connected = all
        .iter()
        .filter(|r| r.text.to_ascii_lowercase().contains("connected"))
        .count();
    let summary = if all.is_empty() {
        "Connections will appear here as the proxy runs.".to_owned()
    } else if problems > 0 {
        format!(
            "Recent activity includes {} and {}. Run a connection test if problems persist.",
            counted(connected, "connection"),
            counted(problems, "issue")
        )
    } else {
        match connected {
            0 => "No connections yet.".to_owned(),
            1 => "The only recent connection succeeded.".to_owned(),
            _ => format!("All {connected} recent connections succeeded."),
        }
    };
    let shown: Vec<&Row> = all
        .iter()
        .filter(|r| !issues_only || !r.text.starts_with("[+]"))
        .collect();
    let mut rows: Vec<Row> = shown[shown.len().saturating_sub(VIEW_ROWS)..]
        .iter()
        .map(|&r| r.clone())
        .collect();
    if rows.is_empty() {
        let text = if issues_only {
            "[+] No issues in the log."
        } else {
            "[i] No entries yet."
        };
        rows.push(Row {
            time: String::new(),
            text: text.to_owned(),
        });
    }
    View { rows, summary }
}

/// The recent entries for the clipboard, unfiltered but redacted like a report.
pub fn copy_text(all: &[Row]) -> String {
    let lines: Vec<_> = all[all.len().saturating_sub(VIEW_ROWS)..]
        .iter()
        .map(|r| format!("{} {}", r.time, r.text))
        .collect();
    // Stricter than the original: people paste this into public issues.
    redact(&lines.join("\r\n"))
}

/// The latest entry for the status page.
pub fn latest(all: &[Row]) -> String {
    all.last()
        .and_then(|r| Some(format!("{}  {}", r.time.get(..5)?, r.text.get(4..)?)))
        .unwrap_or_else(|| "No entries yet".to_owned())
}
