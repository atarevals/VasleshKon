//! Rules for the Windows hosts file, on bytes. Nothing here reads or writes the file.
//!
//! Every byte that is not ours stays as it was (decision D2), which the original does not do.

use crate::services::Service;

const BEGIN: &[u8] = b"# >>> VasleshKon BEGIN (generated automatically - do not edit)";
const END: &[u8] = b"# <<< VasleshKon END";
/// Marks a line of the user's that we switched off, so the file itself says how to undo it.
const DISABLED: &[u8] = b"# VasleshKon disabled: ";
const BOM: &[u8] = b"\xef\xbb\xbf";

#[derive(Debug, PartialEq, Eq)]
pub struct Applied {
    pub bytes: Vec<u8>,
    pub changed: bool,
    /// The lines that now sit behind the prefix, as they were.
    pub disabled: Vec<Vec<u8>>,
    /// Lines with our prefix that cannot be undone. They are left as they are.
    pub left: Vec<Vec<u8>>,
    /// A marker had no partner.
    pub damaged: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Cleaned {
    pub bytes: Vec<u8>,
    pub left: Vec<Vec<u8>>,
    pub damaged: bool,
}

/// The file is UTF-16 or holds NUL bytes, so adding lines would only damage it further.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotText;

/// Each line keeps its ending.
type Lines = Vec<Vec<u8>>;

fn split(hosts: &[u8]) -> Lines {
    hosts
        .split_inclusive(|&b| b == b'\n')
        .map(<[u8]>::to_vec)
        .collect()
}

/// A line without its ending. All trailing CR and LF count, so that a line keeps the same
/// content when a block is appended after a bare CR.
fn content(line: &[u8]) -> &[u8] {
    let end = line.iter().rposition(|&b| b != b'\r' && b != b'\n');
    &line[..end.map_or(0, |at| at + 1)]
}

/// The byte order marks a line starts with.
fn marks(line: &[u8]) -> &[u8] {
    let after = line.chunks(BOM.len()).take_while(|&c| c == BOM).count();
    &line[..after * BOM.len()]
}

/// The content without byte order marks. Any line may become the first one, so all are read
/// alike.
fn text(lines: &Lines, at: usize) -> &[u8] {
    let line = content(&lines[at]);
    &line[marks(line).len()..]
}

/// The first and last line of every complete block, and the markers without a partner.
fn markers(lines: &Lines) -> (Vec<(usize, usize)>, Vec<usize>, bool) {
    let (mut blocks, mut open_ends, mut stray_end) = (Vec::new(), Vec::new(), false);
    let mut open = None;
    for at in 0..lines.len() {
        match text(lines, at).trim_ascii_end() {
            BEGIN => open_ends.extend(open.replace(at)),
            END => match open.take() {
                Some(begin) => blocks.push((begin, at)),
                None => stray_end = true,
            },
            _ => {}
        }
    }
    open_ends.extend(open);
    (blocks, open_ends, stray_end)
}

/// Whether a line is exactly one that a block of ours holds.
fn is_ours(line: &[u8]) -> bool {
    let line = line.trim_ascii_end();
    if let Some(list) = line.strip_prefix(b"# Services: ") {
        return list
            .split(|&b| b == b',')
            .all(|name| Service::ALL.iter().any(|s| s.name().as_bytes() == name));
    }
    if let Some(time) = line.strip_prefix(b"# Installed: ") {
        let shape = b"0000-00-00 00:00";
        return time.len() == shape.len()
            && time.iter().zip(shape).all(|(&b, &s)| match s {
                b'0' => b.is_ascii_digit(),
                _ => b == s,
            });
    }
    line.strip_prefix(b"127.0.0.1\t").is_some_and(|host| {
        Service::ALL
            .iter()
            .any(|s| s.domains().iter().any(|domain| domain.as_bytes() == host))
    })
}

/// Removes a BEGIN that never ends, with the lines after it that are exactly ours.
/// Returns whether any marker was unpaired. A lone END stays.
fn repair(lines: &mut Lines) -> bool {
    let (_, open_ends, stray_end) = markers(lines);
    let mut drop = vec![false; lines.len()];
    for &begin in &open_ends {
        drop[begin] = true;
        let after = drop.iter_mut().enumerate().skip(begin + 1);
        for (at, dropped) in after {
            if text(lines, at).trim_ascii_end() == BEGIN {
                break;
            }
            *dropped |= is_ours(text(lines, at));
        }
    }
    let mark = match drop.first() {
        Some(true) => marks(&lines[0]).to_vec(),
        _ => Vec::new(),
    };
    let mut at = 0;
    lines.retain(|_| {
        at += 1;
        !drop[at - 1]
    });
    if !mark.is_empty() {
        lines.insert(0, mark);
    }
    !open_ends.is_empty() || stray_end
}

/// Takes every complete block out, with the separator that was added in front of it.
///
/// A blank line goes in front of the block. When the file had no final newline, the block gets
/// none either, which is how removal knows that the newline before the blank line is ours too.
fn strip_blocks(lines: &mut Lines) {
    for (begin, end) in markers(lines).0.into_iter().rev() {
        let mark = match begin {
            0 => marks(&lines[0]).to_vec(),
            _ => Vec::new(),
        };
        let at_end = end + 1 == lines.len();
        let ended = lines[end].ends_with(b"\n");
        lines.drain(begin..=end);
        if !mark.is_empty() {
            lines.insert(0, mark);
        }
        if !at_end || begin == 0 || lines[begin - 1] != b"\r\n" {
            continue;
        }
        if ended {
            lines.remove(begin - 1);
        } else if begin >= 2 && lines[begin - 2].ends_with(b"\r\n") {
            lines.remove(begin - 1);
            let previous = &mut lines[begin - 2];
            previous.truncate(previous.len() - 2);
        }
    }
}

/// Uninstall: our blocks, the leftovers of a damaged one, and every line we disabled.
pub fn remove(hosts: &[u8]) -> Cleaned {
    let mut lines = split(hosts);
    let damaged = repair(&mut lines);
    // Before the block goes: it says which services the lines were disabled for.
    let left = restore(&mut lines);
    strip_blocks(&mut lines);
    Cleaned {
        bytes: lines.concat(),
        left,
        damaged,
    }
}

/// The lines of the block, without endings. `installed` is the local time, `yyyy-MM-dd HH:mm`.
fn block(services: &[Service], installed: &str) -> Vec<Vec<u8>> {
    let names: Vec<_> = services.iter().map(|s| s.name()).collect();
    let header = [
        BEGIN.to_vec(),
        format!("# Services: {}", names.join(",")).into_bytes(),
        format!("# Installed: {installed}").into_bytes(),
    ];
    let entries = services
        .iter()
        .flat_map(|s| s.domains())
        .map(|domain| format!("127.0.0.1\t{domain}").into_bytes());
    header
        .into_iter()
        .chain(entries)
        .chain([END.to_vec()])
        .collect()
}

/// Same services and entries. The install time does not count.
fn same_block(old: &[Vec<u8>], new: &[Vec<u8>]) -> bool {
    let timeless = |lines: &[Vec<u8>]| -> Vec<Vec<u8>> {
        lines
            .iter()
            .map(|line| content(line).to_vec())
            .filter(|line| !line.starts_with(b"# Installed: "))
            .collect()
    };
    timeless(old) == timeless(new)
}

/// What one foreign line needs.
#[derive(PartialEq, Eq)]
enum Foreign {
    Keep,
    /// It names only our domains.
    Conflict,
    /// The line without our names.
    Mixed(Vec<u8>),
}

fn domains(services: &[Service]) -> Vec<&'static str> {
    services.iter().flat_map(|s| s.domains()).copied().collect()
}

fn foreign(line: &[u8], domains: &[&str]) -> Foreign {
    let code = line.split(|&b| b == b'#').next().unwrap_or_default();
    let blank = |b: &u8| matches!(b, b' ' | b'\t' | b'\r' | 0x0b | 0x0c);
    let mut tokens = Vec::new();
    let mut at = 0;
    while let Some(offset) = code[at..].iter().position(|b| !blank(b)) {
        let start = at + offset;
        at = start
            + code[start..]
                .iter()
                .position(blank)
                .unwrap_or(code.len() - start);
        tokens.push(start..at);
    }

    let ours = |token: &std::ops::Range<usize>| {
        domains
            .iter()
            .any(|d| d.as_bytes().eq_ignore_ascii_case(&line[token.clone()]))
    };
    let names = tokens.get(1..).unwrap_or_default();
    let kept: Vec<usize> = (1..tokens.len()).filter(|&i| !ours(&tokens[i])).collect();
    if names.len() == kept.len() {
        return Foreign::Keep;
    }
    if kept.is_empty() {
        return Foreign::Conflict;
    }

    let address = &tokens[0];
    let mut result = line[..address.end].to_vec();
    for (position, &index) in kept.iter().enumerate() {
        // The first name that stays follows the address as the first name did.
        let gap = match position {
            0 => address.end..tokens[1].start,
            _ => tokens[index - 1].end..tokens[index].start,
        };
        result.extend_from_slice(&line[gap]);
        result.extend_from_slice(&line[tokens[index].clone()]);
    }
    let last = tokens.last().map_or(0, |token| token.end);
    result.extend_from_slice(&line[last..]);
    Foreign::Mixed(result)
}

/// The line ending, empty for a last line without one.
fn ending(line: &[u8]) -> &[u8] {
    &line[content(line).len()..]
}

/// A whole line: the byte order marks it had, then `parts`.
fn rebuilt(old: &[u8], parts: &[&[u8]]) -> Vec<u8> {
    [marks(old), &parts.concat()].concat()
}

/// The services named by the first block.
fn block_services(lines: &Lines, blocks: &[(usize, usize)]) -> Vec<Service> {
    let Some(&(begin, end)) = blocks.first() else {
        return Vec::new();
    };
    let list = (begin..=end).find_map(|at| {
        text(lines, at)
            .trim_ascii_end()
            .strip_prefix(b"# Services: ")
    });
    Service::ALL
        .into_iter()
        .filter(|s| {
            list.is_some_and(|list| list.split(|&b| b == b',').any(|n| n == s.name().as_bytes()))
        })
        .collect()
}

/// Whether `next` is what some choice of services leaves of a mixed line.
fn is_reduced(original: &[u8], next: &[u8]) -> bool {
    (1..1_u8 << Service::ALL.len()).any(|choice| {
        let chosen: Vec<_> = Service::ALL
            .into_iter()
            .enumerate()
            .filter(|(bit, _)| choice & (1 << bit) != 0)
            .map(|(_, service)| service)
            .collect();
        matches!(foreign(original, &domains(&chosen)), Foreign::Mixed(rest) if rest == next)
    })
}

/// Whether a disabled line without a reduced line after it was a whole entry of ours.
fn was_whole(original: &[u8], selected: &[Service]) -> bool {
    let only = |services: &[Service]| foreign(original, &domains(services)) == Foreign::Conflict;
    if selected.is_empty() {
        // With no block to say, only a line naming one service is certain.
        Service::ALL.iter().any(|&service| only(&[service]))
    } else {
        only(selected)
    }
}

/// Undoes disabled lines, bottom up so that a line disabled twice unwinds. A disabled line is
/// undone when its reduced line still follows it, or when it was a whole entry. Returns the
/// rest, which stay as they are.
fn restore(lines: &mut Lines) -> Vec<Vec<u8>> {
    let blocks = markers(lines).0;
    let selected = block_services(lines, &blocks);
    let mut left = Vec::new();
    for at in (0..lines.len()).rev() {
        if blocks.iter().any(|&(b, e)| (b..=e).contains(&at)) {
            continue;
        }
        let Some(original) = text(lines, at).strip_prefix(DISABLED).map(<[u8]>::to_vec) else {
            continue;
        };
        if at + 1 < lines.len() && is_reduced(&original, text(lines, at + 1)) {
            let reduced = lines.remove(at + 1);
            lines[at] = rebuilt(&lines[at], &[&original, ending(&reduced)]);
        } else if was_whole(&original, &selected) {
            lines[at] = rebuilt(&lines[at], &[&original, ending(&lines[at])]);
        } else {
            left.push(content(&lines[at]).to_vec());
        }
    }
    left.reverse();
    left
}

/// Switches off every foreign entry for `domains`, keeping the user's other names on a line of
/// their own. Returns the original lines.
fn disable(lines: &mut Lines, domains: &[&str]) -> Vec<Vec<u8>> {
    let blocks = markers(lines).0;
    let mut disabled = Vec::new();
    // Bottom up, so that inserting does not move the lines still to be read.
    for at in (0..lines.len()).rev() {
        if blocks.iter().any(|&(b, e)| (b..=e).contains(&at)) {
            continue;
        }
        let original = text(lines, at).to_vec();
        let end = ending(&lines[at]).to_vec();
        match foreign(&original, domains) {
            Foreign::Keep => continue,
            Foreign::Conflict => {
                lines[at] = rebuilt(&lines[at], &[DISABLED, &original, &end]);
            }
            Foreign::Mixed(reduced) => {
                // The pair needs a line break even where the file has none or a bare CR.
                let break_after = if end == b"\n" {
                    &b"\n"[..]
                } else {
                    &b"\r\n"[..]
                };
                lines[at] = rebuilt(&lines[at], &[DISABLED, &original, break_after]);
                lines.insert(at + 1, [&reduced[..], &end].concat());
            }
        }
        disabled.push(original);
    }
    disabled.reverse();
    disabled
}

/// Install or repair. One block with the same entries is left as it is; a different single
/// block is replaced where it stands; otherwise the block goes to the end of the file.
pub fn apply(hosts: &[u8], services: &[Service], installed: &str) -> Result<Applied, NotText> {
    if hosts.starts_with(b"\xff\xfe") || hosts.starts_with(b"\xfe\xff") || hosts.contains(&0) {
        return Err(NotText);
    }
    let mut lines = split(hosts);
    let damaged = repair(&mut lines);
    // Start from the user's own lines, so that a new selection leaves nothing behind.
    let left = restore(&mut lines);
    let disabled = disable(&mut lines, &domains(services));

    let new = block(services, installed);
    match markers(&lines).0[..] {
        [(begin, end)] if same_block(&lines[begin..=end], &new) => {}
        [(begin, end)] => {
            let ending = lines[end][content(&lines[end]).len()..].to_vec();
            let mut replacement: Lines = new.iter().map(|l| [l, &b"\r\n"[..]].concat()).collect();
            if let Some(last) = replacement.last_mut() {
                *last = [END, &ending].concat();
            }
            if begin == 0 {
                let mark = marks(&lines[0]).to_vec();
                replacement[0].splice(0..0, mark);
            }
            lines.splice(begin..=end, replacement);
        }
        _ => {
            strip_blocks(&mut lines);
            let mut bytes = lines.concat();
            let ended = bytes.is_empty() || bytes.ends_with(b"\n");
            if !bytes.is_empty() {
                bytes.extend_from_slice(if ended { b"\r\n" } else { b"\r\n\r\n" });
            }
            bytes.extend(new.join(&b"\r\n"[..]));
            if ended {
                bytes.extend_from_slice(b"\r\n");
            }
            lines = split(&bytes);
        }
    }

    let bytes = lines.concat();
    Ok(Applied {
        changed: bytes != hosts,
        bytes,
        disabled,
        left,
        damaged,
    })
}
