//! Edits to the two Discord files that point its updater at the local bridge.
//!
//! Pure: bytes in, bytes out. Every byte outside our own keys is kept. An endpoint on our
//! loopback port (`http://127.0.0.1:44380`, any path) is ours. A deadline is ours only when it
//! is exactly one we write and the marker or record says so.

use std::collections::HashSet;
use std::ops::Range;

pub const BRIDGE_URL: &str = "http://127.0.0.1:44380/";

const ENDPOINT: &str = "NEW_UPDATE_ENDPOINT";
const DEADLINE: &str = "DESKTOP_TTI_UPDATE_CHECK_DEADLINE_MS";
const MARKER: &str = "VasleshKon_MANAGED_UPDATE";
const TOML_ENDPOINT: &str = "new_update_endpoint";
const BRIDGE_DEADLINE: &str = "8000";
const DIRECT_DEADLINE: &str = "5000";

const MAX_BYTES: usize = 1 << 20;
const MAX_DEPTH: usize = 128;
const BOM: &[u8] = b"\xef\xbb\xbf";

/// Why a file was left alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refused(pub &'static str);

const BAD_JSON: Refused = Refused("the file is not valid JSON");
const BAD_TOML: Refused = Refused("the file is not valid TOML");

/// What the caller should do with the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Write {
    Keep,
    Replace(Vec<u8>),
    Delete,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub write: Write,
    /// Replaces the stored record.
    pub record: Record,
}

/// What we changed in one file. The caller stores it and passes it back.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Record {
    pub changes: Vec<Change>,
    /// Set while the whole content is still ours, over a missing or blank file.
    pub created: Option<Created>,
}

/// One value we wrote. Both values are the bytes as they appear in the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub key: String,
    /// `None` when we added the key.
    pub before: Option<Vec<u8>>,
    pub after: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Created {
    /// `None` when there was no file.
    pub before: Option<Vec<u8>>,
    pub after: Vec<u8>,
}

impl Record {
    fn has(&self, key: &str) -> bool {
        self.changes.iter().any(|change| change.key == key)
    }

    /// Keeps the first `before`, so a second change still restores the user's file.
    fn note(&mut self, key: &str, before: Option<&[u8]>, after: &[u8]) {
        match self.changes.iter_mut().find(|change| change.key == key) {
            Some(change) => change.after = after.to_vec(),
            None => self.changes.push(Change {
                key: key.into(),
                before: before.map(<[u8]>::to_vec),
                after: after.to_vec(),
            }),
        }
    }

    fn take(&mut self, key: &str) -> Option<Change> {
        let index = self.changes.iter().position(|change| change.key == key)?;
        Some(self.changes.remove(index))
    }

    /// Call with the content before and after an apply.
    fn track_created(&mut self, content: Option<&[u8]>, after: &[u8]) {
        if content.is_none_or(blank) {
            self.created = Some(Created {
                before: content.map(<[u8]>::to_vec),
                after: after.to_vec(),
            });
        } else if self.created_is(content) {
            if let Some(created) = &mut self.created {
                created.after = after.to_vec();
            }
        } else {
            self.created = None;
        }
    }

    fn created_is(&self, content: Option<&[u8]>) -> bool {
        self.created
            .as_ref()
            .is_some_and(|created| content == Some(created.after.as_slice()))
    }

    /// Undoes a creation that nobody has touched since.
    fn uncreate(&self, content: Option<&[u8]>) -> Option<Edit> {
        let created = self.created.as_ref()?;
        self.created_is(content).then(|| Edit {
            write: match &created.before {
                Some(before) => Write::Replace(before.clone()),
                None => Write::Delete,
            },
            record: Record::default(),
        })
    }
}

fn edit(content: Option<&[u8]>, text: Vec<u8>, record: Record) -> Edit {
    let write = if content == Some(text.as_slice()) {
        Write::Keep
    } else {
        Write::Replace(text)
    };
    Edit { write, record }
}

fn keep(record: Record) -> Edit {
    Edit {
        write: Write::Keep,
        record,
    }
}

fn readable(content: &[u8]) -> Result<(), Refused> {
    if content.len() > MAX_BYTES {
        return Err(Refused("the file is over 1 MiB"));
    }
    // Splicing single bytes into UTF-16 would corrupt it.
    if content.contains(&0) {
        return Err(Refused("the file is UTF-16 or binary"));
    }
    Ok(())
}

fn bom_len(text: &[u8]) -> usize {
    if text.starts_with(BOM) { BOM.len() } else { 0 }
}

fn blank(text: &[u8]) -> bool {
    text[bom_len(text)..].iter().all(u8::is_ascii_whitespace)
}

fn is_quoted(token: &[u8]) -> bool {
    matches!(token.first(), Some(b'"' | b'\''))
}

/// The text of a quoted JSON string, or of a one-line TOML string.
fn unquote(token: &[u8]) -> String {
    // A damaged stored record can hand in a lone quote.
    let inner = token.get(1..token.len() - 1).unwrap_or_default();
    if token[0] == b'\'' {
        return String::from_utf8_lossy(inner).into_owned();
    }
    let mut out = Vec::with_capacity(inner.len());
    let mut bytes = inner.iter().copied();
    while let Some(byte) = bytes.next() {
        if byte != b'\\' {
            out.push(byte);
            continue;
        }
        let Some(escape) = bytes.next() else { break };
        let digits = match escape {
            b'u' => 4,
            b'U' => 8,
            other => {
                out.push(match other {
                    b'b' => 8,
                    b'f' => 12,
                    b'n' => b'\n',
                    b'r' => b'\r',
                    b't' => b'\t',
                    other => other,
                });
                continue;
            }
        };
        let code = bytes.by_ref().take(digits).try_fold(0u32, |code, digit| {
            Some(code.wrapping_mul(16) + char::from(digit).to_digit(16)?)
        });
        let decoded = code.and_then(char::from_u32).unwrap_or('\u{fffd}');
        out.extend_from_slice(decoded.encode_utf8(&mut [0; 4]).as_bytes());
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Whether two value tokens mean the same, however a string is escaped.
fn same(a: &[u8], b: &[u8]) -> bool {
    a == b || (is_quoted(a) && is_quoted(b) && unquote(a) == unquote(b))
}

fn quoted_bridge_url() -> Vec<u8> {
    format!("\"{BRIDGE_URL}\"").into_bytes()
}

/// Any path on our own port: nothing else has a working reason to point the updater there.
fn is_our_url(token: &[u8]) -> bool {
    if !is_quoted(token) {
        return false;
    }
    let url = unquote(token);
    let ours = BRIDGE_URL.trim_end_matches('/');
    url.get(..ours.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(ours))
        && matches!(
            url.as_bytes().get(ours.len()),
            None | Some(b'/' | b'?' | b'#')
        )
}

/// Whether a value we recorded is still ours to revert. The endpoint may have been reshaped on
/// our port, and an earlier user value must still come back.
fn still_ours(token: &[u8], change: &Change) -> bool {
    same(token, &change.after) || is_our_url(token)
}

fn is_default_url(url: &str) -> bool {
    url.trim_end_matches('/')
        .eq_ignore_ascii_case("https://updates.discord.com")
}

// --- settings.json ---

/// Points `settings.json` at the bridge, or back away from it. `None` is a missing file.
pub fn settings_json(
    content: Option<&[u8]>,
    bridge: bool,
    record: &Record,
) -> Result<Edit, Refused> {
    let before = content.unwrap_or_default();
    readable(before)?;
    let text = if content.is_none_or(blank) {
        [&before[..bom_len(before)], b"{}"].concat()
    } else {
        before.to_vec()
    };
    let mut file = Json::open(text, record.clone())?;

    if bridge {
        let replaceable = match file.get(ENDPOINT) {
            None => !file.has_other_case(ENDPOINT),
            Some(token) => {
                token == b"null"
                    || is_our_url(token)
                    || is_quoted(token) && {
                        let url = unquote(token);
                        url.trim().is_empty() || is_default_url(&url)
                    }
            }
        };
        if replaceable {
            file.set(ENDPOINT, &quoted_bridge_url())?;
        }
    } else if file.get(ENDPOINT).is_some_and(is_our_url) {
        file.revert(ENDPOINT)?;
    }

    let target = if bridge {
        BRIDGE_DEADLINE
    } else {
        DIRECT_DEADLINE
    };
    let marked = file.get(MARKER) == Some(b"true");
    let ours = match file.get(DEADLINE) {
        None => !file.has_other_case(DEADLINE),
        Some(token) => {
            [BRIDGE_DEADLINE, DIRECT_DEADLINE]
                .iter()
                .any(|own| token == own.as_bytes())
                && (marked || file.record.has(DEADLINE))
        }
    };
    if ours {
        file.set(DEADLINE, target.as_bytes())?;
        if !file.has_other_case(MARKER) {
            file.set(MARKER, b"true")?;
        }
    }

    let mut record = file.record;
    record.track_created(content, &file.text);
    Ok(edit(content, file.text, record))
}

/// Takes back everything in `settings.json` that is ours.
pub fn restore_settings_json(content: Option<&[u8]>, record: &Record) -> Result<Edit, Refused> {
    let Some(before) = content else {
        return Ok(keep(Record::default()));
    };
    if let Some(edit) = record.uncreate(content) {
        return Ok(edit);
    }
    readable(before)?;
    if blank(before) {
        return Ok(keep(Record::default()));
    }
    let mut file = Json::open(before.to_vec(), record.clone())?;
    for key in [ENDPOINT, DEADLINE, MARKER] {
        if file.record.has(key) {
            file.revert(key)?;
        }
    }
    // Values an earlier version wrote, which no record covers.
    if file.get(ENDPOINT).is_some_and(is_our_url) {
        file.remove(ENDPOINT)?;
    }
    if file.get(MARKER) == Some(b"true") {
        let deadline = file.get(DEADLINE);
        if deadline == Some(BRIDGE_DEADLINE.as_bytes())
            || deadline == Some(DIRECT_DEADLINE.as_bytes())
        {
            file.remove(DEADLINE)?;
        }
        file.remove(MARKER)?;
    }
    Ok(edit(content, file.text, Record::default()))
}

struct Member {
    key: String,
    start: usize,
    value: Range<usize>,
}

/// The top level of one JSON object. Nested values are checked and skipped.
struct Object {
    members: Vec<Member>,
    /// Position of the closing brace.
    close: usize,
}

struct Json {
    text: Vec<u8>,
    object: Object,
    record: Record,
}

impl Json {
    fn open(text: Vec<u8>, mut record: Record) -> Result<Self, Refused> {
        let object = parse_object(&text)?;
        let mut file = Self {
            text,
            object,
            record: Record::default(),
        };
        // A value that changed since we wrote it now belongs to whoever changed it.
        record.changes.retain(|change| {
            file.get(&change.key)
                .is_some_and(|token| still_ours(token, change))
        });
        file.record = record;
        Ok(file)
    }

    fn member(&self, key: &str) -> Option<usize> {
        self.object.members.iter().position(|m| m.key == key)
    }

    /// The same key in another case is the user's, and adding ours beside it would be ambiguous.
    fn has_other_case(&self, key: &str) -> bool {
        self.object
            .members
            .iter()
            .any(|m| m.key != key && m.key.eq_ignore_ascii_case(key))
    }

    fn get(&self, key: &str) -> Option<&[u8]> {
        let member = &self.object.members[self.member(key)?];
        Some(&self.text[member.value.clone()])
    }

    fn splice(&mut self, range: Range<usize>, with: &[u8]) -> Result<(), Refused> {
        self.text.splice(range, with.iter().copied());
        self.object = parse_object(&self.text)?;
        Ok(())
    }

    fn set(&mut self, key: &str, token: &[u8]) -> Result<(), Refused> {
        let old = self.get(key).map(<[u8]>::to_vec);
        if old.as_deref().is_some_and(|old| same(old, token)) {
            return Ok(());
        }
        // A leftover of ours is not something to bring back.
        let theirs = old.as_deref().filter(|old| !is_our_url(old));
        self.record.note(key, theirs, token);
        match self.member(key) {
            Some(index) => self.splice(self.object.members[index].value.clone(), token),
            None => {
                let mut added = [b"\"", key.as_bytes(), b"\":", token].concat();
                // Before the first member, so removing it again is exact.
                let at = match self.object.members.first() {
                    Some(first) => {
                        added.push(b',');
                        first.start
                    }
                    None => self.object.close,
                };
                self.splice(at..at, &added)
            }
        }
    }

    fn remove(&mut self, key: &str) -> Result<(), Refused> {
        let Some(index) = self.member(key) else {
            return Ok(());
        };
        let members = &self.object.members;
        let member = &members[index];
        let range = if let Some(next) = members.get(index + 1) {
            member.start..next.start
        } else if index > 0 {
            members[index - 1].value.end..member.value.end
        } else {
            member.start..member.value.end
        };
        self.splice(range, b"")
    }

    /// Puts back what was there before us, or removes the key.
    fn revert(&mut self, key: &str) -> Result<(), Refused> {
        match self.record.take(key).and_then(|change| change.before) {
            Some(before) => match self.member(key) {
                Some(index) => self.splice(self.object.members[index].value.clone(), &before),
                None => Ok(()),
            },
            None => self.remove(key),
        }
    }
}

fn parse_object(text: &[u8]) -> Result<Object, Refused> {
    let mut scan = Scanner {
        text,
        at: bom_len(text),
    };
    if !scan.eat(b'{') {
        return Err(Refused("the file does not hold a JSON object"));
    }
    let mut members = Vec::new();
    if !scan.eat(b'}') {
        loop {
            scan.space();
            let start = scan.at;
            let key = scan.string().ok_or(BAD_JSON)?;
            let key = unquote(&text[key]);
            if !scan.eat(b':') {
                return Err(BAD_JSON);
            }
            let value = scan.value(1).ok_or(BAD_JSON)?;
            members.push(Member { key, start, value });
            if scan.eat(b'}') {
                break;
            }
            if !scan.eat(b',') {
                return Err(BAD_JSON);
            }
        }
    }
    let close = scan.at - 1;
    scan.space();
    if scan.at != text.len() {
        return Err(BAD_JSON);
    }
    let mut seen = HashSet::new();
    if !members
        .iter()
        .all(|m| seen.insert(m.key.to_ascii_lowercase()))
    {
        return Err(Refused("a key appears twice"));
    }
    Ok(Object { members, close })
}

struct Scanner<'a> {
    text: &'a [u8],
    at: usize,
}

impl Scanner<'_> {
    fn peek(&self) -> Option<u8> {
        self.text.get(self.at).copied()
    }

    fn space(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\r' | b'\n')) {
            self.at += 1;
        }
    }

    fn eat(&mut self, byte: u8) -> bool {
        self.space();
        let found = self.peek() == Some(byte);
        self.at += usize::from(found);
        found
    }

    fn string(&mut self) -> Option<Range<usize>> {
        let start = self.at;
        if self.peek()? != b'"' {
            return None;
        }
        self.at += 1;
        loop {
            match self.peek()? {
                b'"' => break,
                b'\\' => self.at += 2,
                0..0x20 => return None,
                _ => self.at += 1,
            }
        }
        self.at += 1;
        Some(start..self.at)
    }

    fn value(&mut self, depth: usize) -> Option<Range<usize>> {
        self.space();
        let start = self.at;
        match self.peek()? {
            b'"' => {
                self.string()?;
            }
            b'{' => self.container(b'}', depth)?,
            b'[' => self.container(b']', depth)?,
            _ => {
                while self
                    .peek()
                    .is_some_and(|b| b.is_ascii_alphanumeric() || b"+-.".contains(&b))
                {
                    self.at += 1;
                }
                let word = std::str::from_utf8(&self.text[start..self.at]).ok()?;
                let number = word.starts_with(|c: char| c == '-' || c.is_ascii_digit())
                    && word.ends_with(|c: char| c.is_ascii_digit())
                    && word.parse::<f64>().is_ok();
                if !number && !["true", "false", "null"].contains(&word) {
                    return None;
                }
            }
        }
        Some(start..self.at)
    }

    fn container(&mut self, close: u8, depth: usize) -> Option<()> {
        if depth == MAX_DEPTH {
            return None;
        }
        self.at += 1;
        if self.eat(close) {
            return Some(());
        }
        loop {
            if close == b'}' {
                self.space();
                self.string()?;
                if !self.eat(b':') {
                    return None;
                }
            }
            self.value(depth + 1)?;
            if self.eat(close) {
                return Some(());
            }
            if !self.eat(b',') {
                return None;
            }
        }
    }
}

// --- launcher_settings.toml ---

/// Points `launcher_settings.toml` at the bridge. With `bridge` off it takes every line of ours
/// away again, which is also the restore. `None` is a missing file.
pub fn launcher_toml(
    content: Option<&[u8]>,
    bridge: bool,
    record: &Record,
) -> Result<Edit, Refused> {
    if content.is_none() && !bridge {
        return Ok(keep(Record::default()));
    }
    let before = content.unwrap_or_default();
    readable(before)?;
    let mut lines = endpoint_lines(before)?;
    let mut text = before.to_vec();
    let mut record = record.clone();
    record.changes.retain(|change| {
        lines.iter().any(|line| {
            line.value
                .clone()
                .is_some_and(|value| still_ours(&before[value], change))
        })
    });
    let url = quoted_bridge_url();

    if bridge {
        // One value the user set, on any line, means the key is taken.
        let taken = lines.iter().any(|line| {
            line.value.clone().is_none_or(|value| {
                let token = &before[value];
                !is_our_url(token) && !is_default_url(&unquote(token))
            })
        });
        if !taken {
            if lines.is_empty() {
                let line = [TOML_ENDPOINT.as_bytes(), b" = ", &url, b"\n"].concat();
                text.splice(bom_len(before)..bom_len(before), line);
                record.note(TOML_ENDPOINT, None, &url);
            }
            // Last first, so the earlier positions stay valid.
            let mut theirs = None;
            let mut replaced = false;
            for value in lines.iter().rev().filter_map(|line| line.value.clone()) {
                let token = &before[value.clone()];
                if !same(token, &url) {
                    // A leftover of ours is not something to bring back.
                    if !is_our_url(token) {
                        theirs = Some(token);
                    }
                    replaced = true;
                    text.splice(value, url.iter().copied());
                }
            }
            if replaced {
                record.note(TOML_ENDPOINT, theirs, &url);
            }
        }
        record.track_created(content, &text);
        return Ok(edit(content, text, record));
    }

    if let Some(edit) = record.uncreate(content) {
        return Ok(edit);
    }
    let mut original = record.take(TOML_ENDPOINT).and_then(|change| change.before);
    lines.retain(|line| {
        line.value
            .clone()
            .is_some_and(|value| is_our_url(&before[value]))
    });
    // Last first, so the earlier positions stay valid. The first gets the replaced value back.
    for (index, line) in lines.iter().enumerate().rev() {
        let (range, with) = match (&line.value, original.take_if(|_| index == 0)) {
            (Some(value), Some(token)) => (value.clone(), token),
            _ => (line.span.clone(), Vec::new()),
        };
        text.splice(range, with);
    }
    // As the original does, a file that held only our lines goes with them.
    if !lines.is_empty() && blank(&text) {
        return Ok(Edit {
            write: Write::Delete,
            record: Record::default(),
        });
    }
    Ok(edit(content, text, Record::default()))
}

/// The tray's repair: adds our line only when the file has no such key at all.
pub fn add_launcher_endpoint(content: Option<&[u8]>, record: &Record) -> Result<Edit, Refused> {
    let before = content.unwrap_or_default();
    readable(before)?;
    if endpoint_lines(before)?.is_empty() {
        launcher_toml(content, true, record)
    } else {
        Ok(keep(record.clone()))
    }
}

/// A top-level statement for our key.
struct Line {
    /// The whole line, newline included.
    span: Range<usize>,
    /// The string token, when the line is a plain `key = "..."`.
    value: Option<Range<usize>>,
}

fn skip_blank(text: &[u8], mut at: usize) -> usize {
    while matches!(text.get(at), Some(b' ' | b'\t' | b'\r')) {
        at += 1;
    }
    at
}

/// The position after the string that opens at `at`, or `None` when it never closes.
fn toml_string(text: &[u8], at: usize) -> Option<usize> {
    let quote = *text.get(at)?;
    let triple = [quote; 3];
    let long = text[at..].starts_with(&triple);
    let mut at = at + if long { 3 } else { 1 };
    loop {
        let byte = *text.get(at)?;
        if byte == b'\\' && quote == b'"' {
            at += 2;
            continue;
        }
        if long && text[at..].starts_with(&triple) {
            // Up to two more quotes belong to the content.
            let run = text[at..].iter().take_while(|&&b| b == quote).count();
            return Some(at + run.min(5));
        }
        if !long && byte == quote {
            return Some(at + 1);
        }
        if !long && byte == b'\n' {
            return None;
        }
        at += 1;
    }
}

/// Reads to the end of a statement. Returns where the next line starts and where the last
/// token ended.
fn toml_rest(text: &[u8], mut at: usize) -> Option<(usize, usize)> {
    let (mut depth, mut end) = (0usize, at);
    while let Some(&byte) = text.get(at) {
        match byte {
            b'"' | b'\'' => at = toml_string(text, at)?,
            b'[' | b'{' => {
                depth += 1;
                at += 1;
            }
            b']' | b'}' => {
                depth = depth.checked_sub(1)?;
                at += 1;
            }
            b'#' => {
                while text.get(at).is_some_and(|&b| b != b'\n') {
                    at += 1;
                }
                continue;
            }
            b'\n' => {
                at += 1;
                if depth == 0 {
                    return Some((at, end));
                }
                continue;
            }
            b' ' | b'\t' | b'\r' => {
                at += 1;
                continue;
            }
            _ => at += 1,
        }
        end = at;
    }
    (depth == 0).then_some((at, end))
}

fn endpoint_lines(text: &[u8]) -> Result<Vec<Line>, Refused> {
    let mut lines = Vec::new();
    let mut at = bom_len(text);
    let mut top_level = true;
    while at < text.len() {
        let start = at;
        at = skip_blank(text, at);
        match text.get(at) {
            None => break,
            Some(&first @ (b'\n' | b'#' | b'[')) => {
                top_level &= first != b'[';
                at = toml_rest(text, at).ok_or(BAD_TOML)?.0;
            }
            Some(_) => {
                let mut name = None;
                let mut dotted = false;
                loop {
                    let segment = at;
                    if is_quoted(&text[at..]) {
                        at = toml_string(text, at).ok_or(BAD_TOML)?;
                    } else {
                        while text
                            .get(at)
                            .is_some_and(|&b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
                        {
                            at += 1;
                        }
                    }
                    if at == segment {
                        return Err(BAD_TOML);
                    }
                    let segment = &text[segment..at];
                    if name.is_none() {
                        name = Some(if is_quoted(segment) {
                            unquote(segment)
                        } else {
                            String::from_utf8_lossy(segment).into_owned()
                        });
                    } else {
                        dotted = true;
                    }
                    at = skip_blank(text, at);
                    if text.get(at) != Some(&b'.') {
                        break;
                    }
                    at = skip_blank(text, at + 1);
                }
                if text.get(at) != Some(&b'=') {
                    return Err(BAD_TOML);
                }
                let value = skip_blank(text, at + 1);
                let (next, end) = toml_rest(text, value).ok_or(BAD_TOML)?;
                if end == value {
                    return Err(BAD_TOML);
                }
                if top_level && name.as_deref() == Some(TOML_ENDPOINT) {
                    let token = &text[value..end];
                    let plain = !dotted
                        && is_quoted(token)
                        && !token.starts_with(b"\"\"\"")
                        && !token.starts_with(b"'''")
                        && toml_string(text, value) == Some(end);
                    lines.push(Line {
                        span: start..next,
                        value: plain.then_some(value..end),
                    });
                }
                at = next;
            }
        }
    }
    Ok(lines)
}
