//! The local HTTP listener for Discord's updater (B-014). It fetches the few allowed routes over
//! verified TLS 1.3. The rules are in `vk_core::discord`.

use std::io::{self, Read, Write};
use std::net::{Shutdown, SocketAddrV4, TcpListener, TcpStream};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::time::sleep;
use vk_core::discord::{Refusal, Relay, Request, RequestReader, ResponseReader, Stop};
use vk_core::methods::Method;
use vk_core::session::{bridge_connected, bridge_plan};

use crate::tls::{TlsClient, TlsStream, Versions};
use crate::transport::{Proxy, Shared, connect, lock, reset_on_close};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const CLIENT_WRITE_TIMEOUT: Duration = Duration::from_secs(30);
/// For all attempts together. The last one may run over it.
const SEARCH_LIMIT: Duration = Duration::from_secs(15);
const CONNECT_TIMEOUT: Duration = Duration::from_millis(2500);
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
const TRANSFER_TIMEOUT: Duration = Duration::from_secs(30);
const ACCEPT_RETRY: Duration = Duration::from_millis(100);
const BUFFER: usize = 32 * 1024;

struct Bridge {
    shared: Arc<Shared>,
    tls: TlsClient,
    port: u16,
}

/// Serves `listener` until the proxy is dropped. Uses the proxy's addresses and methods.
pub fn start(listener: TcpListener, proxy: &Proxy, tls: TlsClient) -> io::Result<()> {
    let shared = proxy.shared.clone();
    listener.set_nonblocking(true)?;
    let port = listener.local_addr()?.port();
    let listener = {
        let _context = shared.relays.enter();
        tokio::net::TcpListener::from_std(listener)?
    };
    shared.log(&format!(
        "[+] Discord TLS 1.3 update bridge ready (127.0.0.1:{port})."
    ));
    let bridge = Arc::new(Bridge {
        shared: shared.clone(),
        tls,
        port,
    });
    shared.relays.spawn(accept(bridge, listener));
    Ok(())
}

async fn accept(bridge: Arc<Bridge>, listener: tokio::net::TcpListener) {
    loop {
        let accepted = listener.accept().await;
        let Ok(client) = accepted.and_then(|(client, _)| client.into_std()) else {
            sleep(ACCEPT_RETRY).await;
            continue;
        };
        let serving = bridge.clone();
        bridge.shared.background(move |shared| {
            if let Err(e) = serving.serve(&client) {
                let message = format!("[!] Discord TLS 1.3 update bridge error: {e}");
                shared.log_once("bridge-err", 30, &message);
            }
        });
    }
}

impl Bridge {
    fn serve(&self, mut client: &TcpStream) -> io::Result<()> {
        client.set_nonblocking(false)?;
        client.set_nodelay(true)?;
        client.set_read_timeout(Some(REQUEST_TIMEOUT))?;
        client.set_write_timeout(Some(CLIENT_WRITE_TIMEOUT))?;
        let request = match read_request(client)? {
            Ok(request) => request,
            Err(stop) => return end(client, stop),
        };

        let start = Instant::now();
        let host = request.host;
        let Some((mut server, method)) = self.connect(host) else {
            let message = format!("[!] Discord TLS 1.3 update bridge could not connect: {host}");
            self.shared
                .log_once(&format!("bridge-fail{host}"), 30, &message);
            return end(client, Stop::Refuse(Refusal::ConnectFailed));
        };
        server.write_all(&request.message)?;
        server.flush()?;

        let mut buffer = vec![0; BUFFER];
        let (relay, used, count) = match read_head(&mut server, &request, self.port, &mut buffer) {
            Ok(head) => head,
            Err(stop) => return end(client, stop),
        };
        let (method, ms) = (method.name(), start.elapsed().as_millis());
        let message = format!("[+] Discord update bridge (TLS 1.3): {host} · {method} · {ms} ms");
        self.shared
            .log_once(&format!("bridge-ok{host}{method}"), 15, &message);

        match relay {
            Relay::Complete(response) => client.write_all(&response),
            Relay::Stream { head, length } => {
                client.write_all(&head)?;
                let stopping = || self.shared.is_stopping();
                let held = used..count;
                let result = copy_body(&mut server, client, &mut buffer, held, length, stopping);
                if result.is_err() {
                    // Without a length, a normal close would look like the end of the body.
                    reset_on_close(client)?;
                }
                result
            }
        }
    }

    /// Tries methods and addresses until one completes a verified TLS 1.3 handshake.
    fn connect(&self, host: &str) -> Option<(TlsStream, Method)> {
        let shared = &self.shared;
        let mode = shared.settings.mode;
        let addresses = shared.resolve(host).filter(|ips| !ips.is_empty())?;
        shared.reload();
        let plan = {
            let methods = &mut lock(&shared.memory).methods;
            bridge_plan(host, mode, &addresses, methods, shared.now())
        };
        let start = Instant::now();
        for (method, address) in plan {
            if shared.is_stopping() || start.elapsed() >= SEARCH_LIMIT {
                return None;
            }
            let target = SocketAddrV4::new(address, shared.settings.server_port);
            let Some(socket) = connect(target, CONNECT_TIMEOUT) else {
                continue;
            };
            let versions = Versions::Tls13;
            let handshake = self
                .tls
                .handshake(socket, host, method, versions, HANDSHAKE_TIMEOUT);
            if let Ok(server) = handshake {
                server.sock.set_read_timeout(Some(TRANSFER_TIMEOUT)).ok()?;
                server.sock.set_write_timeout(Some(TRANSFER_TIMEOUT)).ok()?;
                let methods = &mut lock(&shared.memory).methods;
                bridge_connected(host, mode, method, address, methods);
                return Some((server, method));
            }
        }
        None
    }
}

fn read_request(mut client: &TcpStream) -> io::Result<Result<Request, Stop>> {
    let mut reader = RequestReader::default();
    let mut buffer = [0; 4096];
    loop {
        let count = client.read(&mut buffer)?;
        if count == 0 {
            return Ok(reader.end());
        }
        match reader.push(&buffer[..count]) {
            Ok(Some((request, _))) => return Ok(Ok(request)),
            Ok(None) => {}
            Err(stop) => return Ok(Err(stop)),
        }
    }
}

/// Reads until it is clear how to answer. `buffer[used..count]` is then the start of the body.
fn read_head(
    server: &mut TlsStream,
    request: &Request,
    port: u16,
    buffer: &mut [u8],
) -> Result<(Relay, usize, usize), Stop> {
    let mut reader = ResponseReader::new(request, port);
    loop {
        match server.read(buffer) {
            Ok(0) => {
                let response = reader.end().map_err(Stop::Refuse)?;
                return Ok((Relay::Complete(response), 0, 0));
            }
            Ok(count) => {
                if let Some((relay, used)) = reader.push(&buffer[..count])? {
                    return Ok((relay, used, count));
                }
            }
            // A cut connection, unlike a clean end, never completes a response.
            Err(_) => return Err(Stop::Refuse(Refusal::IncompleteResponse)),
        }
    }
}

/// Copies `length` bytes, or everything until the server ends the connection properly.
/// `held` is the part of the body that is already in `buffer`.
fn copy_body(
    server: &mut TlsStream,
    mut client: &TcpStream,
    buffer: &mut [u8],
    held: std::ops::Range<usize>,
    length: Option<u64>,
    stopping: impl Fn() -> bool,
) -> io::Result<()> {
    let mut left = length.unwrap_or(u64::MAX);
    let mut part = held;
    loop {
        let size = usize::try_from(left).map_or(part.len(), |left| left.min(part.len()));
        client.write_all(&buffer[part.start..part.start + size])?;
        left -= size as u64;
        if left == 0 {
            return Ok(());
        }
        if stopping() {
            return Err(io::Error::other("VasleshKon is stopping"));
        }
        part = 0..server.read(buffer)?;
        if part.is_empty() {
            return match length {
                None => Ok(()),
                Some(_) => Err(io::ErrorKind::UnexpectedEof.into()),
            };
        }
    }
}

fn end(mut client: &TcpStream, stop: Stop) -> io::Result<()> {
    if let Stop::Refuse(refusal) = stop {
        client.write_all(&refusal.response())?;
        client.shutdown(Shutdown::Write)?;
    }
    Ok(())
}
