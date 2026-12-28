//! ClientHello handling and send plans (B-012). The caller owns the sockets and the clock.
//! Server sockets must have Nagle's algorithm off, or the planned segments are merged.

use std::ops::Range;
use std::time::Duration;

use crate::config::Mode;
use crate::methods::Method;

const HELLO_LIMIT: usize = 16384;
const HELLO_RECORDS: usize = 32;
const FLIGHT_LIMIT: usize = 256 * 1024;
const FLIGHT_RECORDS: usize = 64;
const RECORD_LIMIT: usize = 18432;

/// Why bytes from a peer were refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rejected(pub &'static str);

/// A complete ClientHello, rebuilt from its records.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hello {
    /// The first record header with the length of the whole handshake message.
    pub header: [u8; 5],
    pub body: Vec<u8>,
}

/// Moves bytes of one TLS record from `input` into `partial`. The header is checked as soon as
/// it is whole. Returns the record, header included, once it is complete.
fn next_record(
    partial: &mut Vec<u8>,
    input: &mut &[u8],
    check: impl Fn(&[u8], usize) -> Result<(), Rejected>,
) -> Result<Option<Vec<u8>>, Rejected> {
    loop {
        let need = match partial.get(..5) {
            Some(header) => 5 + usize::from(u16::from_be_bytes([header[3], header[4]])),
            None => 5,
        };
        if need > 5 && partial.len() == need {
            return Ok(Some(std::mem::take(partial)));
        }
        if input.is_empty() {
            return Ok(None);
        }
        let (head, rest) = input.split_at(input.len().min(need - partial.len()));
        partial.extend_from_slice(head);
        *input = rest;
        if let Ok(header) = <&[u8; 5]>::try_from(partial.as_slice()) {
            check(
                header,
                usize::from(u16::from_be_bytes([header[3], header[4]])),
            )?;
        }
    }
}

/// Collects a ClientHello from a byte stream. Discard the reader after `Some` or an error.
#[derive(Debug, Default)]
pub struct HelloReader {
    partial: Vec<u8>,
    header: [u8; 5],
    body: Vec<u8>,
    records: usize,
}

impl HelloReader {
    /// On completion also returns how many of `bytes` were used. Otherwise all were used.
    pub fn push(&mut self, bytes: &[u8]) -> Result<Option<(Hello, usize)>, Rejected> {
        let mut input = bytes;
        loop {
            let held = self.body.len();
            let record = next_record(&mut self.partial, &mut input, |header, size| {
                if header[..2] != [22, 3] {
                    Err(Rejected("not a TLS handshake record"))
                } else if size == 0 || held + size > HELLO_LIMIT {
                    Err(Rejected("invalid ClientHello record length"))
                } else {
                    Ok(())
                }
            })?;
            let Some(record) = record else {
                return Ok(None);
            };
            if self.records == 0 {
                self.header.copy_from_slice(&record[..5]);
            }
            self.records += 1;
            self.body.extend_from_slice(&record[5..]);

            if let &[kind, a, b, c, ..] = self.body.as_slice() {
                let expected = 4 + u32::from_be_bytes([0, a, b, c]) as usize;
                if kind != 1
                    || !(40..=HELLO_LIMIT).contains(&expected)
                    || self.body.len() > expected
                {
                    return Err(Rejected("invalid ClientHello"));
                }
                if self.body.len() == expected {
                    let mut header = self.header;
                    header[3..].copy_from_slice(&(expected as u16).to_be_bytes());
                    let body = std::mem::take(&mut self.body);
                    return Ok(Some((Hello { header, body }, bytes.len() - input.len())));
                }
            }
            if self.records == HELLO_RECORDS {
                return Err(Rejected("too many ClientHello records"));
            }
        }
    }
}

/// The lower-case host name of a ClientHello handshake message and where it sits in `body`.
pub fn parse_sni(body: &[u8]) -> Option<(String, Range<usize>)> {
    let byte = |at: usize| body.get(at).map(|&b| usize::from(b));
    let word = |at: usize| Some(byte(at)? << 8 | byte(at + 1)?);

    if byte(0)? != 1 {
        return None;
    }
    let mut at = 4 + 2 + 32; // Handshake header, version, random.
    at += 1 + byte(at)?; // Session id.
    at += 2 + word(at)?; // Cipher suites.
    at += 1 + byte(at)?; // Compression methods.
    let end = body.len().min(at + 2 + word(at)?);
    at += 2;
    while at + 4 <= end {
        let (kind, length) = (word(at)?, word(at + 2)?);
        at += 4;
        // Server name extension whose first entry is a host name.
        if kind == 0 && byte(at + 2)? == 0 {
            let size = word(at + 3)?;
            let range = at + 5..at + 5 + size;
            if size == 0 || size > 253 {
                return None;
            }
            let name = body.get(range.clone())?;
            let valid = |&c: &u8| c.is_ascii_alphanumeric() || c == b'-' || c == b'.';
            if !name.iter().all(valid) {
                return None;
            }
            let name = name.iter().map(|&c| c.to_ascii_lowercase() as char);
            return Some((name.collect(), range));
        }
        at += length;
    }
    None
}

/// One thing the server socket must do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    Send(Vec<u8>),
    /// One send call with MSG_OOB. The last byte is the urgent one, which the server removes.
    SendUrgent(Vec<u8>),
    /// Set TTL to 1, so the first hop discards what follows and Windows retransmits it later.
    LowTtl,
    /// Put the TTL back to its earlier value.
    RestoreTtl,
    Wait(Duration),
}

#[derive(Default)]
struct Steps(Vec<Step>);

impl Steps {
    fn send(&mut self, bytes: &[u8]) {
        if !bytes.is_empty() {
            self.0.push(Step::Send(bytes.to_vec()));
        }
    }

    fn wait(&mut self, milliseconds: u64) {
        self.0.push(Step::Wait(Duration::from_millis(milliseconds)));
    }

    fn urgent(&mut self, bytes: &[u8]) {
        self.0.push(Step::SendUrgent([bytes, b"a"].concat()));
    }

    /// A segment that is lost on purpose and arrives late.
    fn lost(&mut self, bytes: &[u8]) {
        self.0.push(Step::LowTtl);
        self.send(bytes);
        self.wait(5);
        self.0.push(Step::RestoreTtl);
    }

    fn lost_urgent(&mut self, bytes: &[u8]) {
        self.0.push(Step::LowTtl);
        self.urgent(bytes);
        self.wait(5);
        self.0.push(Step::RestoreTtl);
    }

    /// The first `until` bytes go one at a time, the rest together.
    fn trickle(&mut self, bytes: &[u8], until: usize, delay: u64) {
        let (slow, rest) = bytes.split_at(until.min(bytes.len()));
        for byte in slow {
            self.send(std::slice::from_ref(byte));
            self.wait(delay);
        }
        self.send(rest);
    }
}

/// How to send a ClientHello with a method. `name` is the SNI range from `parse_sni`.
/// `None` for `auto`, an empty or out-of-bounds name, or a body too large for one record.
pub fn plan(method: Method, header: [u8; 5], body: &[u8], name: Range<usize>) -> Option<Vec<Step>> {
    if name.is_empty() || name.end > body.len() || body.len() > usize::from(u16::MAX) {
        return None;
    }
    let record = |range: Range<usize>| {
        let mut bytes = header[..3].to_vec();
        bytes.extend((range.len() as u16).to_be_bytes());
        bytes.extend_from_slice(&body[range]);
        bytes
    };
    let length = body.len();
    // Split points inside the body: after the first letter of the name and in its middle.
    let first = name.start + 1;
    let middle = name.start + (name.len() / 2).max(1);
    let all = [&header[..], body].concat();
    let split_in_two = || [record(0..first), record(first..length)].concat();

    let mut steps = Steps::default();
    let mode = match method {
        Method::Plain => {
            steps.send(&all);
            return Some(steps.0);
        }
        Method::Packed => {
            if middle >= length {
                steps.send(&record(0..length));
            } else {
                steps.send(&[record(0..middle), record(middle..length)].concat());
            }
            return Some(steps.0);
        }
        Method::Manual(mode) => mode,
    };
    match mode {
        Mode::Auto => return None,
        Mode::Oob2 => {
            steps.urgent(&all[..1]);
            steps.wait(5);
            steps.send(&all[1..]);
        }
        Mode::Oob | Mode::OobMid => {
            let cut = 5 + if mode == Mode::Oob { first } else { middle };
            steps.urgent(&all[..cut]);
            steps.wait(5);
            steps.send(&all[cut..]);
        }
        Mode::OobDis => {
            let cut = 5 + first;
            let lost = all.len().saturating_sub(cut + 1).min(2);
            steps.urgent(&all[..cut]);
            steps.wait(4);
            if lost > 0 {
                steps.lost(&all[cut..cut + lost]);
            }
            steps.send(&all[cut + lost..]);
        }
        Mode::DisOob | Mode::DisOobSni => {
            let cut = if mode == Mode::DisOob { 1 } else { 5 + first };
            steps.lost_urgent(&all[..cut]);
            steps.send(&all[cut..]);
        }
        Mode::SplitDis => {
            let cut = (all.len() - 1).min(5 + name.start + 2);
            steps.send(&all[..1]);
            steps.wait(4);
            steps.lost(&all[1..cut]);
            steps.send(&all[cut..]);
        }
        Mode::OobTls => {
            steps.urgent(&record(0..first));
            steps.wait(5);
            steps.send(&record(first..length));
        }
        Mode::Disorder | Mode::DisorderSni => {
            let cut = if mode == Mode::Disorder { 2 } else { 5 + first };
            steps.lost(&all[..cut]);
            steps.send(&all[cut..]);
        }
        Mode::DisorderTls => {
            steps.lost(&record(0..first));
            steps.send(&record(first..length));
        }
        Mode::Split2 => {
            steps.send(&all[..2]);
            steps.wait(5);
            steps.send(&all[2..]);
        }
        Mode::SplitSni => {
            steps.send(&all[..2]);
            steps.wait(4);
            steps.send(&all[2..5 + middle]);
            steps.wait(4);
            steps.send(&all[5 + middle..]);
        }
        Mode::TlsRec | Mode::TlsRecMid | Mode::TlsRec2 => {
            let cut = match mode {
                Mode::TlsRec => first,
                Mode::TlsRecMid => middle,
                _ => length.saturating_sub(1).min(5),
            };
            steps.send(&record(0..cut));
            steps.wait(5);
            steps.send(&record(cut..length));
        }
        Mode::RecFrag => {
            let two = split_in_two();
            let from = (5 + first).saturating_sub(8);
            steps.send(&two[..from]);
            steps.wait(2);
            steps.trickle(&two[from..], 5 + name.end + 5 - from + 4, 1);
        }
        Mode::Multi => {
            let cuts = (first..name.end).step_by(3).chain([name.end, length]);
            let mut previous = 0;
            for cut in cuts {
                if cut <= previous {
                    continue;
                }
                steps.send(&record(previous..cut));
                steps.wait(2);
                previous = cut;
            }
        }
        Mode::Frag => steps.trickle(&all, 5 + name.end + 4, 2),
    }
    Some(steps.0)
}

/// Whether the first bytes from a server look like a handshake rather than an alert or noise.
pub fn is_handshake_reply(reply: &[u8]) -> bool {
    reply.first() == Some(&22)
}

/// What a ServerHello negotiated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServerHello {
    Tls12,
    Tls13,
    /// TLS 1.3 HelloRetryRequest.
    Retry,
}

/// The fixed random value that marks a HelloRetryRequest (RFC 8446 section 4.1.3).
const RETRY_RANDOM: [u8; 32] = [
    0xcf, 0x21, 0xad, 0x74, 0xe5, 0x9a, 0x61, 0x11, 0xbe, 0x1d, 0x8c, 0x02, 0x1e, 0x65, 0xb8, 0x91,
    0xc2, 0xa2, 0x11, 0x16, 0x7a, 0xbb, 0x8c, 0x5e, 0x07, 0x9e, 0x09, 0xe2, 0xc8, 0xa8, 0x33, 0x9c,
];

/// Reads a ServerHello message without its 4-byte handshake header.
pub fn server_hello(message: &[u8]) -> Result<ServerHello, Rejected> {
    let invalid = Rejected("invalid ServerHello");
    if message.len() < 38 {
        return Err(Rejected("incomplete ServerHello"));
    }
    // Version and random, session id, cipher suite and compression method.
    let at = 35 + usize::from(message[34]) + 3;
    let rest = message.get(at..).ok_or(invalid)?;
    if rest.is_empty() {
        return Ok(ServerHello::Tls12);
    }
    let &[a, b, ref extensions @ ..] = rest else {
        return Err(Rejected("invalid TLS extensions"));
    };
    if usize::from(u16::from_be_bytes([a, b])) != extensions.len() {
        return Err(Rejected("invalid TLS extension length"));
    }
    let mut extensions = extensions;
    let mut tls13 = false;
    while let &[a, b, c, d, ref tail @ ..] = extensions {
        let size = usize::from(u16::from_be_bytes([c, d]));
        let (data, tail) = tail
            .split_at_checked(size)
            .ok_or(Rejected("invalid TLS extension"))?;
        tls13 |= [a, b] == [0, 43] && data == [3, 4];
        extensions = tail;
    }
    if !extensions.is_empty() {
        return Err(Rejected("incomplete TLS extension"));
    }
    Ok(if !tls13 {
        ServerHello::Tls12
    } else if message[2..34] == RETRY_RANDOM {
        ServerHello::Retry
    } else {
        ServerHello::Tls13
    })
}

/// Collects the server's first handshake flight, so that update data is only forwarded once
/// the handshake is known to get through. Discard the reader after `Some` or an error.
#[derive(Debug, Default)]
pub struct FlightReader {
    partial: Vec<u8>,
    flight: Vec<u8>,
    handshake: Vec<u8>,
    parsed: usize,
    records: usize,
    hello: Option<ServerHello>,
    change_cipher: bool,
}

impl FlightReader {
    /// Returns the raw records once the flight is complete, and how many of `bytes` were used.
    pub fn push(&mut self, bytes: &[u8]) -> Result<Option<(Vec<u8>, usize)>, Rejected> {
        let mut input = bytes;
        loop {
            let held = self.flight.len();
            let record = next_record(&mut self.partial, &mut input, |header, size| {
                if header[1] != 3
                    || size == 0
                    || size > RECORD_LIMIT
                    || held + size + 5 > FLIGHT_LIMIT
                {
                    Err(Rejected("invalid TLS record"))
                } else {
                    Ok(())
                }
            })?;
            let Some(record) = record else {
                return Ok(None);
            };
            self.records += 1;
            if self.take(&record)? {
                let flight = std::mem::take(&mut self.flight);
                return Ok(Some((flight, bytes.len() - input.len())));
            }
            if self.records == FLIGHT_RECORDS {
                return Err(Rejected("TLS record limit exceeded"));
            }
        }
    }

    /// Adds one record. True when it completes the flight.
    fn take(&mut self, record: &[u8]) -> Result<bool, Rejected> {
        self.flight.extend_from_slice(record);
        match record[0] {
            0x15 => return Err(Rejected("TLS alert")),
            0x14 if self.hello.is_none() => return Err(Rejected("premature ChangeCipherSpec")),
            0x14 => {
                self.change_cipher = true;
                return Ok(false);
            }
            0x17 if self.hello == Some(ServerHello::Tls13) => return Ok(true),
            0x16 => {}
            _ => return Err(Rejected("unexpected TLS record")),
        }
        // Abbreviated TLS 1.2 handshake: an encrypted Finished follows ChangeCipherSpec.
        if self.change_cipher && self.hello == Some(ServerHello::Tls12) {
            return Ok(true);
        }
        self.handshake.extend_from_slice(&record[5..]);
        while let Some(&[kind, a, b, c]) = self.handshake.get(self.parsed..self.parsed + 4) {
            let length = u32::from_be_bytes([0, a, b, c]) as usize;
            if length > FLIGHT_LIMIT {
                return Err(Rejected("TLS message too large"));
            }
            let start = self.parsed + 4;
            let Some(message) = self.handshake.get(start..start + length) else {
                break;
            };
            match self.hello {
                None if kind != 2 => return Err(Rejected("expected ServerHello")),
                None => {
                    let hello = server_hello(message)?;
                    self.hello = Some(hello);
                    // The client must send another ClientHello.
                    if hello == ServerHello::Retry {
                        return Ok(true);
                    }
                }
                // ServerHelloDone.
                Some(ServerHello::Tls12) if kind == 14 => return Ok(true),
                Some(_) => {}
            }
            self.parsed = start + length;
        }
        Ok(false)
    }
}
