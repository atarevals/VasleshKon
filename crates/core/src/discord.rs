//! Rules for the local Discord update bridge (B-014). The caller owns the sockets and TLS.

use crate::hello::Rejected;

/// The only download hosts a `/_dl/` route may name.
const DOWNLOAD_HOSTS: [&str; 5] = [
    "dl2.discordapp.net",
    "stable.dl2.discordapp.net",
    "canary.dl2.discordapp.net",
    "ptb.dl2.discordapp.net",
    "dl.discordapp.net",
];
const MANIFEST_HOST: &str = "updates.discord.com";
const TARGET_LIMIT: usize = 2048;

const REQUEST_LINE_LIMIT: usize = 4096;
const REQUEST_HEADERS: usize = 64;
const STATUS_LINE_LIMIT: usize = 4096;
const RESPONSE_LINE_LIMIT: usize = 8192;
const RESPONSE_HEADERS: usize = 128;
const FORWARDED: [&str; 5] = [
    "User-Agent",
    "Accept",
    "Range",
    "If-None-Match",
    "If-Modified-Since",
];
const RETURNED: [&str; 7] = [
    "Content-Type",
    "Content-Range",
    "Accept-Ranges",
    "ETag",
    "Last-Modified",
    "Cache-Control",
    "Location",
];
/// A larger manifest or chunked body is refused.
pub const BODY_LIMIT: usize = 4 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Route<'a> {
    pub host: &'static str,
    pub path: &'a str,
    /// The response lists download URLs that must point back at the bridge.
    pub rewrite_manifest: bool,
}

/// Maps a request target to an upstream. Anything not listed here has no upstream.
pub fn route(target: &str) -> Option<Route<'_>> {
    if !target.starts_with('/')
        || target.len() > TARGET_LIMIT
        || !target.bytes().all(|b| b.is_ascii_graphic() && b != b'\\')
        || target.contains("..")
    {
        return None;
    }
    if target.starts_with("/distributions/") {
        return Some(Route {
            host: MANIFEST_HOST,
            path: target,
            rewrite_manifest: true,
        });
    }
    let rest = target.strip_prefix("/_dl/")?;
    let (name, path) = rest.split_at(rest.find('/')?);
    let host = DOWNLOAD_HOSTS
        .into_iter()
        .find(|host| host.eq_ignore_ascii_case(name))?;
    Some(Route {
        host,
        path,
        rewrite_manifest: false,
    })
}

/// Points download URLs at the bridge. Port 0 leaves the text alone.
pub fn rewrite_manifest(text: &str, port: u16) -> String {
    let mut result = text.to_owned();
    if port != 0 {
        for host in DOWNLOAD_HOSTS {
            let local = format!("http://127.0.0.1:{port}/_dl/{host}/");
            result = result.replace(&format!("https://{host}/"), &local);
        }
    }
    result
}

/// An error that is answered locally.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    BadRequest,
    Forbidden,
    MethodNotAllowed,
    ConnectFailed,
    EmptyResponse,
    IncompleteResponse,
}

impl Refusal {
    /// The complete response. The connection closes after it.
    pub fn response(self) -> Vec<u8> {
        let (status, message) = match self {
            Self::BadRequest => ("400 Bad Request", "Invalid request"),
            Self::Forbidden => ("403 Forbidden", "Forbidden path"),
            Self::MethodNotAllowed => ("405 Method Not Allowed", "Method not allowed"),
            Self::ConnectFailed => ("502 Bad Gateway", "Upstream TLS 1.3 connection failed"),
            Self::EmptyResponse => ("502 Bad Gateway", "Empty upstream response"),
            Self::IncompleteResponse => ("502 Bad Gateway", "Incomplete upstream response"),
        };
        format!(
            "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\n\
             Content-Length: {}\r\nConnection: close\r\n\r\n{message}",
            message.len()
        )
        .into_bytes()
    }
}

/// How to end an exchange that cannot be served.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// Close without a reply.
    Close(Rejected),
    /// Send `Refusal::response`, then close.
    Refuse(Refusal),
}

impl From<Rejected> for Stop {
    fn from(rejected: Rejected) -> Self {
        Self::Close(rejected)
    }
}

/// Bytes outside ASCII read as `?`.
fn ascii(bytes: Vec<u8>) -> String {
    bytes
        .into_iter()
        .map(|b| if b.is_ascii() { b as char } else { '?' })
        .collect()
}

/// The next line of `input` without its line ending, or `None` until one is complete.
fn next_line(
    partial: &mut Vec<u8>,
    input: &mut &[u8],
    limit: usize,
) -> Result<Option<String>, Rejected> {
    while let Some((&byte, rest)) = input.split_first() {
        *input = rest;
        if byte == b'\n' {
            if partial.last() == Some(&b'\r') {
                partial.pop();
            }
            return Ok(Some(ascii(std::mem::take(partial))));
        }
        partial.push(byte);
        if partial.len() >= limit {
            return Err(Rejected("HTTP line too long"));
        }
    }
    Ok(None)
}

/// The trimmed name and value of a header line. Lines without a name are skipped.
fn header(line: &str) -> Option<(&str, &str)> {
    let (name, value) = line.split_once(':').filter(|(name, _)| !name.is_empty())?;
    Some((name.trim(), value.trim()))
}

/// A control byte other than tab, which another HTTP parser might read as a line ending.
fn has_control(text: &str) -> bool {
    text.bytes().any(|b| b.is_ascii_control() && b != b'\t')
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Head,
}

/// A request that may go upstream.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub method: Method,
    pub host: &'static str,
    pub rewrite_manifest: bool,
    /// The bytes to send over verified TLS to `host`.
    pub message: Vec<u8>,
}

/// Collects a request head. Discard the reader after `Some` or a stop.
#[derive(Debug, Default)]
pub struct RequestReader {
    partial: Vec<u8>,
    method: Option<Result<Method, Refusal>>,
    target: String,
    headers: Vec<(String, String)>,
    count: usize,
}

impl RequestReader {
    /// On completion also returns how many of `bytes` were used.
    pub fn push(&mut self, bytes: &[u8]) -> Result<Option<(Request, usize)>, Stop> {
        let mut input = bytes;
        while let Some(line) = next_line(&mut self.partial, &mut input, REQUEST_LINE_LIMIT)? {
            if self.method.is_none() {
                self.request_line(&line)?;
                continue;
            }
            if !line.is_empty() {
                self.header(&line);
                self.count += 1;
                if self.count < REQUEST_HEADERS {
                    continue;
                }
            }
            return Ok(Some((self.finish()?, bytes.len() - input.len())));
        }
        Ok(None)
    }

    /// Call when the client closes before `push` returned `Some`. As in the original, what
    /// arrived is treated as the whole head.
    pub fn end(mut self) -> Result<Request, Stop> {
        if !self.partial.is_empty() {
            let line = ascii(std::mem::take(&mut self.partial));
            if self.method.is_none() {
                self.request_line(&line)?;
            } else {
                self.header(&line);
            }
        }
        if self.method.is_none() {
            return Err(Stop::Close(Rejected("empty request")));
        }
        self.finish()
    }

    fn request_line(&mut self, line: &str) -> Result<(), Stop> {
        if line.is_empty() {
            return Err(Stop::Close(Rejected("empty request")));
        }
        let mut parts = line.split(' ');
        let (Some(method), Some(target), Some(_version)) =
            (parts.next(), parts.next(), parts.next())
        else {
            return Err(Stop::Refuse(Refusal::BadRequest));
        };
        self.method = Some(if method.eq_ignore_ascii_case("GET") {
            Ok(Method::Get)
        } else if method.eq_ignore_ascii_case("HEAD") {
            Ok(Method::Head)
        } else {
            Err(Refusal::MethodNotAllowed)
        });
        self.target = target.to_owned();
        Ok(())
    }

    fn header(&mut self, line: &str) {
        let Some((name, value)) = header(line) else {
            return;
        };
        if !FORWARDED.iter().any(|f| f.eq_ignore_ascii_case(name)) {
            return;
        }
        match self
            .headers
            .iter_mut()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
        {
            Some((_, old)) => *old = value.to_owned(),
            None => self.headers.push((name.to_owned(), value.to_owned())),
        }
    }

    fn finish(&self) -> Result<Request, Stop> {
        let method = self
            .method
            .unwrap_or(Err(Refusal::BadRequest))
            .map_err(Stop::Refuse)?;
        let route = route(&self.target).ok_or(Stop::Refuse(Refusal::Forbidden))?;
        // Stricter than the original, which forwards these and allows header injection.
        if self.headers.iter().any(|(_, value)| has_control(value)) {
            return Err(Stop::Refuse(Refusal::BadRequest));
        }
        let verb = match method {
            Method::Get => "GET",
            Method::Head => "HEAD",
        };
        let mut message = format!("{verb} {} HTTP/1.1\r\nHost: {}\r\n", route.path, route.host);
        if !self
            .headers
            .iter()
            .any(|(name, _)| name.eq_ignore_ascii_case("User-Agent"))
        {
            message.push_str("User-Agent: Discord-Updater/1\r\n");
        }
        for (name, value) in &self.headers {
            message.push_str(&format!("{name}: {value}\r\n"));
        }
        message.push_str("Accept-Encoding: identity\r\nConnection: close\r\n\r\n");
        Ok(Request {
            method,
            host: route.host,
            rewrite_manifest: route.rewrite_manifest,
            message: message.into_bytes(),
        })
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
enum Part {
    #[default]
    Size,
    Data(usize),
    DataEnd,
    Trailers,
}

/// Incremental decoder of a chunked body no larger than `BODY_LIMIT`.
/// Discard it after `Some` or an error.
#[derive(Debug, Default)]
pub struct Chunked {
    part: Part,
    line: Vec<u8>,
    body: Vec<u8>,
}

impl Chunked {
    /// Returns the body after the last chunk and trailers, and how many of `bytes` were used.
    pub fn push(&mut self, bytes: &[u8]) -> Result<Option<(Vec<u8>, usize)>, Rejected> {
        let mut input = bytes;
        loop {
            if let Part::Data(left) = self.part {
                let (data, rest) = input.split_at(left.min(input.len()));
                self.body.extend_from_slice(data);
                input = rest;
                if data.len() < left {
                    self.part = Part::Data(left - data.len());
                    return Ok(None);
                }
                self.part = Part::DataEnd;
            }
            let limit = match self.part {
                Part::Size => 256,
                Part::DataEnd => 16,
                _ => 2048,
            };
            let Some(line) = next_line(&mut self.line, &mut input, limit)? else {
                return Ok(None);
            };
            match self.part {
                Part::Size => {
                    let size = chunk_size(&line).ok_or(Rejected("invalid chunk size"))?;
                    if size > BODY_LIMIT - self.body.len() {
                        return Err(Rejected("update response too large"));
                    }
                    self.part = if size == 0 {
                        Part::Trailers
                    } else {
                        Part::Data(size)
                    };
                }
                Part::DataEnd => self.part = Part::Size,
                Part::Trailers if line.is_empty() => {
                    let used = bytes.len() - input.len();
                    return Ok(Some((std::mem::take(&mut self.body), used)));
                }
                Part::Trailers | Part::Data(_) => {}
            }
        }
    }
}

/// The hexadecimal size before any `;` extension.
fn chunk_size(line: &str) -> Option<usize> {
    let digits = line.split(';').next()?.trim();
    let digits = digits
        .strip_prefix("0x")
        .or_else(|| digits.strip_prefix("0X"))
        .unwrap_or(digits);
    usize::from_str_radix(digits, 16).ok()
}

/// What to do once enough of the upstream response has arrived.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Relay {
    /// The whole response. Write it and close.
    Complete(Vec<u8>),
    /// Write `head`, then copy the upstream bytes that follow: `length` of them, or all until
    /// upstream closes. The response has started, so after a failure only close.
    Stream { head: Vec<u8>, length: Option<u64> },
}

#[derive(Debug)]
enum Framing {
    Chunked(Chunked),
    Length(u64),
    ToClose,
}

/// A manifest is held back until it is whole.
#[derive(Debug)]
struct Manifest {
    framing: Framing,
    body: Vec<u8>,
}

/// Reads the upstream response to one request. Discard it after `Some` or a stop.
#[derive(Debug)]
pub struct ResponseReader {
    head_only: bool,
    rewrite: bool,
    port: u16,
    partial: Vec<u8>,
    received: bool,
    status: u16,
    /// The status line and returned headers, ready to send.
    head: String,
    length: Option<u64>,
    chunked: bool,
    count: usize,
    manifest: Option<Manifest>,
}

impl ResponseReader {
    /// `port` is the one the bridge listens on.
    pub fn new(request: &Request, port: u16) -> Self {
        Self {
            head_only: request.method == Method::Head,
            rewrite: request.rewrite_manifest,
            port,
            partial: Vec::new(),
            received: false,
            status: 0,
            head: String::new(),
            length: None,
            chunked: false,
            count: 0,
            manifest: None,
        }
    }

    /// On completion also returns how many of `bytes` were used.
    pub fn push(&mut self, bytes: &[u8]) -> Result<Option<(Relay, usize)>, Stop> {
        self.received |= !bytes.is_empty();
        let mut input = bytes;
        while self.manifest.is_none() {
            let limit = if self.head.is_empty() {
                STATUS_LINE_LIMIT
            } else {
                RESPONSE_LINE_LIMIT
            };
            let Some(line) = next_line(&mut self.partial, &mut input, limit)? else {
                return Ok(None);
            };
            if self.head.is_empty() {
                self.status_line(&line)?;
                continue;
            }
            if !line.is_empty() {
                self.header(&line)?;
                self.count += 1;
                if self.count < RESPONSE_HEADERS {
                    continue;
                }
            }
            if let Some(stream) = self.end_of_head() {
                return Ok(Some((stream, bytes.len() - input.len())));
            }
        }
        let Some(manifest) = &mut self.manifest else {
            return Ok(None);
        };
        let done = match &mut manifest.framing {
            Framing::Chunked(chunked) => match chunked.push(input)? {
                Some((body, used)) => {
                    manifest.body = body;
                    input = &input[used..];
                    true
                }
                None => {
                    input = &[];
                    false
                }
            },
            Framing::Length(left) => {
                let take = usize::try_from(*left).map_or(input.len(), |left| left.min(input.len()));
                manifest.body.extend_from_slice(&input[..take]);
                input = &input[take..];
                *left -= take as u64;
                *left == 0
            }
            Framing::ToClose => {
                manifest.body.extend_from_slice(input);
                input = &[];
                false
            }
        };
        if manifest.body.len() > BODY_LIMIT {
            return Err(Rejected("update response too large").into());
        }
        Ok(done.then(|| (Relay::Complete(self.finish()), bytes.len() - input.len())))
    }

    /// Call when upstream closes before `push` returned `Some`.
    pub fn end(mut self) -> Result<Vec<u8>, Refusal> {
        match &self.manifest {
            Some(Manifest {
                framing: Framing::ToClose,
                ..
            }) => Ok(self.finish()),
            // Stricter than the original, which sends a truncated manifest as complete.
            _ if self.received => Err(Refusal::IncompleteResponse),
            _ => Err(Refusal::EmptyResponse),
        }
    }

    fn status_line(&mut self, line: &str) -> Result<(), Stop> {
        if line.is_empty() {
            return Err(Stop::Refuse(Refusal::EmptyResponse));
        }
        if has_control(line) {
            return Err(Stop::Refuse(Refusal::IncompleteResponse));
        }
        self.status = line
            .split(' ')
            .nth(1)
            .and_then(|code| code.trim().parse().ok())
            .unwrap_or(0);
        self.head = format!("{line}\r\n");
        Ok(())
    }

    fn header(&mut self, line: &str) -> Result<(), Stop> {
        let Some((name, value)) = header(line) else {
            return Ok(());
        };
        if name.eq_ignore_ascii_case("Content-Length") {
            // The original reads a bad length as 0, which would pass off a cut body as whole.
            let length = value
                .parse()
                .map_err(|_| Stop::Refuse(Refusal::IncompleteResponse))?;
            self.length = Some(length);
        } else if name.eq_ignore_ascii_case("Transfer-Encoding")
            && value.to_ascii_lowercase().contains("chunked")
        {
            self.chunked = true;
        }
        // Stricter than the original, which returns these and allows header injection.
        if RETURNED.iter().any(|r| r.eq_ignore_ascii_case(name)) && !has_control(value) {
            let value = if name.eq_ignore_ascii_case("Location") {
                rewrite_manifest(value, self.port)
            } else {
                value.to_owned()
            };
            self.head.push_str(&format!("{name}: {value}\r\n"));
        }
        Ok(())
    }

    /// Either starts collecting the manifest or returns the head to stream behind.
    fn end_of_head(&mut self) -> Option<Relay> {
        let no_body = self.head_only || matches!(self.status, 100..=199 | 204 | 304);
        if !no_body && self.rewrite && self.status == 200 {
            let framing = match self.length {
                _ if self.chunked => Framing::Chunked(Chunked::default()),
                Some(length) => Framing::Length(length),
                None => Framing::ToClose,
            };
            self.manifest = Some(Manifest {
                framing,
                body: Vec::new(),
            });
            return None;
        }
        let mut head = std::mem::take(&mut self.head);
        let chunked = self.chunked && !no_body;
        if chunked {
            head.push_str("Transfer-Encoding: chunked\r\n");
        } else if let Some(length) = self.length {
            head.push_str(&format!("Content-Length: {length}\r\n"));
        }
        head.push_str("Connection: close\r\n\r\n");
        let length = match () {
            () if no_body => Some(0),
            () if chunked => None,
            () => self.length,
        };
        Some(Relay::Stream {
            head: head.into_bytes(),
            length,
        })
    }

    fn finish(&mut self) -> Vec<u8> {
        let body = self.manifest.take().map(|m| m.body).unwrap_or_default();
        let body = rewrite_manifest(&String::from_utf8_lossy(&body), self.port);
        format!(
            "{}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
            self.head,
            body.len()
        )
        .into_bytes()
    }
}
