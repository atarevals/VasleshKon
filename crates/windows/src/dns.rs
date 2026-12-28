//! The local DNS listener (B-010). Windows sends it only names from the selected services.
//! `vk_core::resolver::answer_query` decides every answer.

use std::io;
use std::net::{SocketAddr, SocketAddrV4, UdpSocket};
use std::os::windows::io::AsRawSocket;
use std::ptr::null_mut;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::Semaphore;
use tokio::time::{sleep, timeout};
use vk_core::resolver::answer_query;
use windows_sys::Win32::Networking::WinSock::{SIO_UDP_CONNRESET, WSAIoctl};

use crate::transport::{Proxy, SOCKET_CHECK, Shared, Trouble};

/// Windows repeats a query that gets no answer, so further ones can wait for that.
const VOICE_LOOKUPS: usize = 32;
const RETRY: Duration = Duration::from_millis(50);
/// Larger than any datagram, because a cut one is reported as an error.
const BUFFER: usize = 65_535;

pub fn bind(address: SocketAddrV4) -> io::Result<UdpSocket> {
    let socket = UdpSocket::bind(address)?;
    // Otherwise a client that has gone away makes the next receive fail.
    let off = 0u32;
    let mut returned = 0;
    // SAFETY: the socket is open, `off` is a 4-byte boolean and no output is requested.
    let result = unsafe {
        WSAIoctl(
            socket.as_raw_socket() as usize,
            SIO_UDP_CONNRESET,
            (&raw const off).cast(),
            size_of_val(&off) as u32,
            null_mut(),
            0,
            &mut returned,
            null_mut(),
            None,
        )
    };
    if result != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(socket)
}

/// Serves a socket from `bind` until the proxy is dropped. If it breaks, the proxy fails.
pub fn start(socket: UdpSocket, proxy: &Proxy) -> io::Result<()> {
    let shared = proxy.shared.clone();
    socket.set_nonblocking(true)?;
    let socket = {
        let _context = shared.relays.enter();
        tokio::net::UdpSocket::from_std(socket)?
    };
    shared.relays.spawn(serve(shared.clone(), Arc::new(socket)));
    Ok(())
}

async fn serve(shared: Arc<Shared>, socket: Arc<tokio::net::UdpSocket>) {
    let _guard = shared.fail_on_exit("The local DNS listener stopped");
    let lookups = Arc::new(Semaphore::new(VOICE_LOOKUPS));
    let proxied = shared.settings.voice_proxied;
    let mut buffer = vec![0; BUFFER];
    let mut trouble = Trouble::default();
    loop {
        let received = timeout(SOCKET_CHECK, socket.recv_from(&mut buffer)).await;
        let Ok(received) = received else {
            if let Err(e) = socket.local_addr() {
                shared.fail(&format!("The local DNS listener stopped: {e}"));
                return;
            }
            continue;
        };
        let (count, client) = match received {
            Ok(received) => received,
            Err(e) if trouble.lasts() => {
                shared.fail(&format!("The local DNS listener stopped: {e}"));
                return;
            }
            Err(_) => {
                sleep(RETRY).await;
                continue;
            }
        };
        let query = &buffer[..count];
        // Only voice hosts need a lookup, which can take seconds. The rest is answered here.
        let mut voice = false;
        let reply = answer_query(query, &shared.settings.services, proxied, |_| {
            voice = true;
            None
        });
        if !voice {
            send(&socket, reply, client);
            continue;
        }
        let Ok(permit) = lookups.clone().try_acquire_owned() else {
            continue;
        };
        let (query, socket) = (query.to_vec(), socket.clone());
        shared.background(move |shared| {
            let _permit = permit;
            let services = &shared.settings.services;
            let reply = answer_query(&query, services, proxied, |host| shared.resolve(host));
            send(&socket, reply, client);
        });
    }
}

fn send(socket: &tokio::net::UdpSocket, reply: Option<Vec<u8>>, client: SocketAddr) {
    if let Some(reply) = reply {
        // A lost answer is asked for again.
        let _ = socket.try_send_to(&reply, client);
    }
}
