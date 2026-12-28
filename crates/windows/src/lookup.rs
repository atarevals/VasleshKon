//! Sends DNS queries and races the resolvers (B-010). `vk_core::resolver` decides which
//! addresses are used, cached or refused. No system resolver or proxy is involved.

use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddrV4, TcpStream, UdpSocket};
use std::ptr::null_mut;
use std::sync::Arc;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use vk_core::diagnose::{parse_txt, txt_query};
use vk_core::discord::Chunked;
use vk_core::methods::Method;
use vk_core::resolver::{
    Answer, Endpoint, LAST_WAVE_WAIT, QUERY_TIMEOUT, RESOLVERS, Resolver, WAVE_WAIT, WAVES,
    accepts, build_query, id_matches, parse_answer,
};
use vk_core::services::DISCORD_UPLOAD;
use windows_sys::Win32::Security::Cryptography::{
    BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom,
};

use crate::tls::{TlsClient, Versions};
use crate::transport::connect;

/// The longest DNS message.
const MESSAGE_LIMIT: usize = 65_535;
/// Room for the HTTP head around a body.
const HEAD_LIMIT: usize = 8192;

pub struct Resolvers {
    tls: TlsClient,
    table: Vec<Resolver>,
}

impl Resolvers {
    pub fn new(tls: TlsClient) -> Self {
        Self::with_table(tls, RESOLVERS.to_vec())
    }

    /// Replaces `resolver::RESOLVERS`, for tests.
    pub fn with_table(tls: TlsClient, table: Vec<Resolver>) -> Self {
        Self { tls, table }
    }

    /// The addresses of `host`. See `race` for what `None` means.
    pub fn lookup(&self, host: &str, order: &[usize]) -> Option<(usize, Answer)> {
        let host = host.to_owned();
        self.race(order, move |tls, resolver| {
            let reply = exchange(tls, resolver.endpoint, |id| build_query(&host, id))?;
            let answer = parse_answer(&reply).map_err(dns_error)?;
            Ok(accepts(resolver, &answer).then_some(answer))
        })
    }

    /// The TXT records of `name`, for the provider lookup of the connection test.
    pub fn lookup_txt(&self, name: &str, order: &[usize]) -> Option<(usize, Vec<String>)> {
        let name = name.to_owned();
        self.race(order, move |tls, resolver| {
            let reply = exchange(tls, resolver.endpoint, |id| txt_query(&name, id))?;
            let records = parse_txt(&reply).map_err(dns_error)?;
            // As for addresses, only an encrypted resolver may say there is nothing.
            let trusted = matches!(resolver.endpoint, Endpoint::Https(_));
            Ok((trusted || !records.is_empty()).then_some(records))
        })
    }

    /// Starts the resolvers of `order` in waves and returns the first answer that counts,
    /// with its index. `None` if nobody gave one in time. Losers finish on their own threads.
    fn race<T: Send + 'static>(
        &self,
        order: &[usize],
        ask: impl Fn(&TlsClient, &Resolver) -> io::Result<Option<T>> + Send + Sync + 'static,
    ) -> Option<(usize, T)> {
        let ask = Arc::new(ask);
        let (sender, replies) = mpsc::channel();
        let mut queue = order
            .iter()
            .filter_map(|&index| Some((index, *self.table.get(index)?)));
        let mut left = queue.clone().count();
        for (wave, size) in WAVES.into_iter().enumerate() {
            for (index, resolver) in queue.by_ref().take(size) {
                let (sender, tls, ask) = (sender.clone(), self.tls.clone(), ask.clone());
                let started = thread::Builder::new().spawn(move || {
                    // Nobody listens once the race is over.
                    let _ = sender.send((index, ask(&tls, &resolver).ok().flatten()));
                });
                if started.is_err() {
                    left -= 1;
                }
            }
            let wait = if wave + 1 == WAVES.len() {
                LAST_WAVE_WAIT
            } else {
                WAVE_WAIT
            };
            // A failure does not start the next wave early.
            let next_wave = Instant::now() + wait;
            while left > 0 {
                let Ok((index, answer)) = replies.recv_timeout(until(next_wave)) else {
                    break;
                };
                left -= 1;
                if let Some(answer) = answer {
                    return Some((index, answer));
                }
            }
        }
        None
    }
}

fn until(deadline: Instant) -> Duration {
    deadline.saturating_duration_since(Instant::now())
}

/// Sends one query and returns the raw reply. DNS over HTTPS uses id 0.
fn exchange(
    tls: &TlsClient,
    endpoint: Endpoint,
    query: impl Fn(u16) -> Option<Vec<u8>>,
) -> io::Result<Vec<u8>> {
    let encode = |id| query(id).ok_or(io::ErrorKind::InvalidInput);
    match endpoint {
        Endpoint::Https(url) => https(tls, url, &encode(0)?),
        Endpoint::UnencryptedUdp(address) => udp(address, &encode(random_id()?)?),
    }
}

fn dns_error(code: u8) -> io::Error {
    io::Error::other(format!("DNS error {code}"))
}

fn udp(address: SocketAddrV4, query: &[u8]) -> io::Result<Vec<u8>> {
    udp_with_timeout(address, query, QUERY_TIMEOUT)
}

fn udp_with_timeout(address: SocketAddrV4, query: &[u8], timeout: Duration) -> io::Result<Vec<u8>> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    socket.set_read_timeout(Some(timeout))?;
    // Connected, so datagrams from anyone else are dropped.
    socket.connect(address)?;
    socket.send(query)?;
    let mut reply = vec![0; MESSAGE_LIMIT];
    let length = socket.recv(&mut reply)?;
    reply.truncate(length);
    if !id_matches(query, &reply) {
        return Err(io::Error::other("wrong DNS id"));
    }
    Ok(reply)
}

/// A read-only check over verified TLS. Never include a real file URL or credentials.
pub(crate) fn attachment_probe(tls: &TlsClient, server: SocketAddrV4) -> Option<(u16, Vec<u8>)> {
    let request = format!(
        "GET /attachments/connectivity-check HTTP/1.1\r\nHost: {DISCORD_UPLOAD}\r\nConnection: close\r\n\r\n"
    );
    let times = Times {
        whole: Duration::from_secs(3),
        read: Duration::from_secs(2),
    };
    https_fetch(tls, server, DISCORD_UPLOAD, &request, times, 4096).ok()
}

/// DNSPro's published resolver also serves its smart DNS route. Ignore any
/// other address in the UDP response, including private and unrelated hosts.
pub(crate) fn dnspro_upload(tls: &TlsClient) -> Option<Answer> {
    const DNSPRO: Ipv4Addr = Ipv4Addr::new(80, 244, 11, 244);
    // A single lost datagram should not decide every upload until the cache expires.
    let reply = [800, 1400].into_iter().find_map(|ms| {
        let query = build_query(DISCORD_UPLOAD, random_id().ok()?)?;
        udp_with_timeout(
            SocketAddrV4::new(DNSPRO, 53),
            &query,
            Duration::from_millis(ms),
        )
        .ok()
    })?;
    let answer = parse_answer(&reply).ok()?;
    if !answer.ips.contains(&DNSPRO) {
        return None;
    }
    let proof = attachment_probe(tls, SocketAddrV4::new(DNSPRO, 443))?;
    vk_core::diagnose::attachment_route_usable(&proof).then(|| Answer {
        ips: vec![DNSPRO],
        ttl: answer.ttl.min(300),
    })
}

fn random_id() -> io::Result<u16> {
    Ok(u16::from_ne_bytes(random_bytes()?))
}
pub(crate) fn random_bytes<const N: usize>() -> io::Result<[u8; N]> {
    let mut id = [0; N];
    // SAFETY: the buffer is writable for the length given, and no algorithm handle is needed.
    let status = unsafe {
        BCryptGenRandom(
            null_mut(),
            id.as_mut_ptr(),
            id.len() as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    if status != 0 {
        return Err(io::Error::other("no random numbers"));
    }
    Ok(id)
}

/// A DNS over HTTPS GET (RFC 8484). The certificate must name the resolver's address.
fn https(tls: &TlsClient, url: &str, query: &[u8]) -> io::Result<Vec<u8>> {
    let (authority, path) = url
        .strip_prefix("https://")
        .and_then(|rest| rest.split_once('/'))
        .ok_or(io::ErrorKind::InvalidInput)?;
    let address: SocketAddrV4 = authority
        .parse()
        .or_else(|_| authority.parse().map(|ip| SocketAddrV4::new(ip, 443)))
        .map_err(|_| io::ErrorKind::InvalidInput)?;
    let request = format!(
        "GET /{path}?dns={} HTTP/1.1\r\nHost: {authority}\r\n\
         Accept: application/dns-message\r\nConnection: close\r\n\r\n",
        base64url(query)
    );
    let times = Times {
        whole: QUERY_TIMEOUT,
        read: QUERY_TIMEOUT,
    };
    let name = address.ip().to_string();
    match https_fetch(tls, address, &name, &request, times, MESSAGE_LIMIT)? {
        (200, body) => Ok(body),
        (status, _) => Err(io::Error::other(format!("HTTP {status}"))),
    }
}

/// How long an exchange may take, and each read or write within it.
#[derive(Clone, Copy)]
pub(crate) struct Times {
    pub whole: Duration,
    pub read: Duration,
}

/// One request over verified TLS to `address`, whose certificate must name `name`. Returns the
/// status and a body of at most `limit` bytes. Everything ends by `times.whole`.
pub(crate) fn https_fetch(
    tls: &TlsClient,
    address: SocketAddrV4,
    name: &str,
    request: &str,
    times: Times,
    limit: usize,
) -> io::Result<(u16, Vec<u8>)> {
    let deadline = Instant::now() + times.whole;
    let socket = connect(address, times.whole).ok_or(io::ErrorKind::ConnectionRefused)?;

    // The handshake reads under one timeout per read, so a trickling server needs a hard stop.
    // Winsock learns late that a `connect_timeout` socket is connected, and a duplicate made
    // before then cannot be shut down. Asking for the peer settles it.
    socket.peer_addr()?;
    let cut = socket.try_clone()?;
    let (_done, finished) = mpsc::channel::<()>();
    thread::Builder::new().spawn(move || {
        if finished.recv_timeout(until(deadline)) == Err(RecvTimeoutError::Timeout) {
            let _ = cut.shutdown(Shutdown::Both);
        }
    })?;

    let timeout = until(deadline)
        .min(times.read)
        .max(Duration::from_millis(1));
    let mut session = tls.handshake(socket, name, Method::Plain, Versions::Tls12And13, timeout)?;
    // A shutdown does not wake a read that already waits, so from here on every single read and
    // write gets only the time that is left.
    let mut bounded = Bounded {
        socket: &mut session.sock,
        deadline,
        each: times.read,
    };
    let mut stream = rustls::Stream::new(&mut session.conn, &mut bounded);
    exchange_http(&mut stream, request, limit)
}

/// The same without TLS, for the bridge on this computer.
pub(crate) fn http_fetch(
    address: SocketAddrV4,
    request: &str,
    times: Times,
    limit: usize,
) -> io::Result<(u16, Vec<u8>)> {
    let deadline = Instant::now() + times.whole;
    let mut socket = connect(address, times.whole).ok_or(io::ErrorKind::ConnectionRefused)?;
    let mut bounded = Bounded {
        socket: &mut socket,
        deadline,
        each: times.read,
    };
    exchange_http(&mut bounded, request, limit)
}

fn exchange_http(
    stream: &mut (impl Read + Write),
    request: &str,
    limit: usize,
) -> io::Result<(u16, Vec<u8>)> {
    stream.write_all(request.as_bytes())?;
    let mut reply = Vec::new();
    let mut buffer = [0; 4096];
    loop {
        if let Some(response) = response(&reply, false, limit)? {
            return Ok(response);
        }
        // A TLS connection cut without close_notify is an error here.
        let length = stream.read(&mut buffer)?;
        if length == 0 {
            let whole = response(&reply, true, limit)?;
            return whole.ok_or_else(|| io::ErrorKind::UnexpectedEof.into());
        }
        reply.extend_from_slice(&buffer[..length]);
        if reply.len() > limit + HEAD_LIMIT {
            return Err(io::Error::other("reply too large"));
        }
    }
}

/// A socket whose reads and writes all end by one deadline.
struct Bounded<'a> {
    socket: &'a mut TcpStream,
    deadline: Instant,
    each: Duration,
}

impl Bounded<'_> {
    fn left(&self) -> io::Result<Option<Duration>> {
        let left = until(self.deadline);
        if left.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        Ok(Some(left.min(self.each)))
    }
}

impl Read for Bounded<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.socket.set_read_timeout(self.left()?)?;
        self.socket.read(buffer)
    }
}

impl Write for Bounded<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.socket.set_write_timeout(self.left()?)?;
        self.socket.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.socket.flush()
    }
}

/// The status and body once the reply is whole. `closed` means the server ended it properly.
fn response(reply: &[u8], closed: bool, limit: usize) -> io::Result<Option<(u16, Vec<u8>)>> {
    let invalid = || io::Error::other("invalid HTTP reply");
    let Some(end) = reply.windows(4).position(|window| window == b"\r\n\r\n") else {
        return Ok(None);
    };
    let head = std::str::from_utf8(&reply[..end]).map_err(|_| invalid())?;
    let mut lines = head.split("\r\n");
    let mut status = lines.next().unwrap_or_default().split(' ');
    if !status.next().is_some_and(|v| v.starts_with("HTTP/1.")) {
        return Err(invalid());
    }
    let code: u16 = status
        .next()
        .and_then(|code| code.parse().ok())
        .ok_or_else(invalid)?;
    let (mut length, mut chunked) = (None, false);
    for (name, value) in lines.filter_map(|line| line.split_once(':')) {
        if name.eq_ignore_ascii_case("Content-Length") {
            let value: usize = value.trim().parse().map_err(|_| invalid())?;
            if value > limit || length.replace(value).is_some_and(|old| old != value) {
                return Err(invalid());
            }
        } else if name.eq_ignore_ascii_case("Transfer-Encoding") {
            chunked |= value.to_ascii_lowercase().contains("chunked");
        }
    }

    let rest = &reply[end + 4..];
    let body = if chunked {
        let decoded = Chunked::default().push(rest).map_err(|_| invalid())?;
        decoded.map(|(body, _)| body)
    } else {
        match length {
            Some(length) => rest.get(..length).map(<[u8]>::to_vec),
            None => closed.then(|| rest.to_vec()),
        }
    };
    Ok(body.map(|body| (code, body)))
}

/// Base64 with the URL alphabet and no padding.
fn base64url(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut text = String::new();
    for chunk in bytes.chunks(3) {
        let mut group = [0; 4];
        group[1..=chunk.len()].copy_from_slice(chunk);
        let group = u32::from_be_bytes(group);
        for place in 0..=chunk.len() {
            text.push(ALPHABET[(group >> (18 - 6 * place)) as usize & 63] as char);
        }
    }
    text
}
