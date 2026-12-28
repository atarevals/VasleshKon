//! Puts the engine together: files, resolvers, probes, network changes, local DNS and the
//! update bridge.

use std::ffi::c_void;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::mem::zeroed;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpListener};
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use vk_core::config::{Dns, LogLevel, Mode, ServiceConfig};
use vk_core::log::{ROTATE_ABOVE, line, recent_half};
use vk_core::methods::{Method, format_saved, parse_saved};
use vk_core::resolver::Answer;
use vk_core::services::{DISCORD_UPLOAD, Service};
use vk_core::session::Probe;
use vk_core::status::{PROXY_PORT, UPDATE_BRIDGE_PORT, VOICE_PORTS};
use windows_sys::Win32::Foundation::{ERROR_SUCCESS, HANDLE};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    CancelMibChangeNotify2, MIB_NOTIFICATION_TYPE, MIB_UNICASTIPADDRESS_ROW, MibAddInstance,
    MibDeleteInstance, NotifyUnicastIpAddressChange,
};
use windows_sys::Win32::Networking::WinSock::AF_UNSPEC;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;

use crate::bridge;
use crate::dns;
use crate::lookup::{Resolvers, attachment_probe, dnspro_upload};
use crate::reason;
use crate::tls::{TlsClient, Versions};
use crate::transport::{Backend, Proxy, Settings, lock};

/// A connection test in another process may save a method, but not often.
const RELOAD_INTERVAL: Duration = Duration::from_secs(10);

const METHOD_FILE: &str = "VasleshKon-strategy.txt";

/// Same contract as `Backend::lookup`.
pub type Lookup = Box<dyn Fn(&str, &[usize]) -> Option<(usize, Answer)> + Send + Sync>;

/// How the engine reaches the network. Tests replace all of it.
pub struct Network {
    pub tls: TlsClient,
    pub lookup: Lookup,
    pub proxy_port: u16,
    /// Not 127.0.0.1, where another DNS program may already listen.
    pub dns: SocketAddrV4,
    pub bridge_port: u16,
    pub server_port: u16,
    pub voice_ports: &'static [u16],
}

impl Network {
    pub fn real() -> io::Result<Self> {
        let tls = TlsClient::new()?;
        let resolvers = Resolvers::new(tls.clone());
        Ok(Self {
            tls,
            lookup: Box::new(move |host, order| resolvers.lookup(host, order)),
            proxy_port: PROXY_PORT,
            dns: SocketAddrV4::new(Ipv4Addr::new(127, 53, 53, 53), 53),
            bridge_port: UPDATE_BRIDGE_PORT,
            server_port: 443,
            voice_ports: &VOICE_PORTS,
        })
    }
}

/// The running proxy, local DNS and bridge. Dropping it stops all of them.
pub struct Engine {
    // Dropped first, so that no change arrives while the proxy stops.
    _changes: Option<AddressChanges>,
    proxy: Arc<Proxy>,
    pub proxy_address: SocketAddr,
    pub dns_address: SocketAddr,
    /// `None` when the bridge is off or its port is taken. The proxy works without it.
    pub bridge_address: Option<SocketAddr>,
}

impl Engine {
    /// Returns once the proxy and local DNS are serving, and fails if either cannot. The bridge
    /// may be missing. `data` is the folder of the log and the saved method.
    pub fn start(config: &ServiceConfig, data: &Path, network: Network) -> io::Result<Self> {
        let files = Files::new(data, config.log);
        let listen = |port| TcpListener::bind((Ipv4Addr::LOCALHOST, port));
        let listener = listen(network.proxy_port).inspect_err(|e| {
            files.log(&format!(
                "[!] 127.0.0.1:{} could not open. Another app may be using this port: {}",
                network.proxy_port,
                reason(e)
            ));
        })?;
        let proxy_address = listener.local_addr()?;
        let socket = dns::bind(network.dns).map_err(|e| {
            files.log(&format!("[!] Could not start local DNS ({}).", reason(&e)));
            io::Error::new(e.kind(), "Could not start the local DNS listener.")
        })?;
        let dns_address = socket.local_addr()?;
        // All or none: a DNS answer cannot tell which port will be used. Without them voice
        // connects directly, as it did before.
        let voice = if config.services.contains(&Service::Discord) {
            let ports = network.voice_ports.iter();
            let opened: io::Result<Vec<_>> = ports.map(|&port| listen(port)).collect();
            opened.unwrap_or_else(|e| {
                let reason = reason(&e);
                files.log(&format!(
                    "[!] Discord voice connects directly because a local port is in use: {reason}"
                ));
                Vec::new()
            })
        } else {
            Vec::new()
        };
        let settings = Settings {
            mode: config.mode,
            services: Service::connected(&config.services),
            dns: config.dns,
            server_port: network.server_port,
            voice_proxied: !voice.is_empty(),
        };
        let backend = Live {
            auto_dns: config.dns == Dns::Auto,
            tls: network.tls.clone(),
            lookup: network.lookup,
            files,
        };
        let proxy = Arc::new(Proxy::start(listener, settings, backend)?);
        for listener in voice {
            proxy.listen(listener)?;
        }
        dns::start(socket, &proxy)?;

        let mut bridge_address = None;
        if config.bridge && config.services.contains(&Service::Discord) {
            let started = listen(network.bridge_port).and_then(|listener| {
                bridge_address = Some(listener.local_addr()?);
                bridge::start(listener, &proxy, network.tls)
            });
            if let Err(e) = started {
                bridge_address = None;
                proxy.shared.log(&format!(
                    "[!] Discord TLS 1.3 update bridge (127.0.0.1:{}) failed to start: {}",
                    network.bridge_port,
                    reason(&e)
                ));
            }
        }

        let changed = proxy.clone();
        let changes = AddressChanges::watch(move || changed.network_changed());
        if let Err(e) = &changes {
            let message = format!("[!] Network changes will not be noticed: {}", reason(e));
            proxy.shared.log(&message);
        }
        Ok(Self {
            _changes: changes.ok(),
            proxy,
            proxy_address,
            dns_address,
            bridge_address,
        })
    }

    /// Forgets what belongs to the old network and checks the connection again. Windows reports
    /// most changes by itself.
    pub fn network_changed(&self) {
        self.proxy.network_changed();
    }

    /// Waits until the proxy or local DNS has broken down. The service then has to end with an
    /// error, so that Windows restarts it.
    pub async fn failed(&self) -> io::Error {
        self.proxy.failed().await
    }
}

struct Live {
    auto_dns: bool,
    tls: TlsClient,
    lookup: Lookup,
    files: Files,
}

impl Backend for Live {
    fn lookup(&self, host: &str, order: &[usize]) -> Option<(usize, Answer)> {
        let (winner, mut answer) = (self.lookup)(host, order)?;
        if self.auto_dns
            && host == DISCORD_UPLOAD
            && let Some(&ip) = answer.ips.first()
            && vk_core::resolver::is_public(ip)
            && let Some(reply) = attachment_probe(&self.tls, SocketAddrV4::new(ip, 443))
            && vk_core::diagnose::attachment_restricted(&reply)
        {
            if let Some(route) = dnspro_upload(&self.tls) {
                self.log("[i] Google Storage declined the direct route. Using DNSPro for Discord attachments only.");
                answer = route;
            } else {
                // Leave this attempt to Discord and try discovery again on the next connection.
                answer.ttl = 0;
            }
        }
        Some((winner, answer))
    }

    fn probe(&self, host: &str, address: SocketAddrV4, method: Mode) -> Probe {
        let method = Method::Manual(method);
        self.tls.probe(host, address, method, Versions::Tls12And13)
    }

    fn save(&self, method: Mode) {
        self.files.save(method);
    }

    fn reload(&self) -> Option<Mode> {
        self.files.reload()
    }

    fn log(&self, message: &str) {
        self.files.log(message);
    }
}

/// The saved method and the log. As in the original, a failed write never stops a connection.
struct Files {
    data: PathBuf,
    seen: Mutex<Seen>,
    log: Mutex<PathBuf>,
    problems_only: bool,
}

/// What is known about the file of the saved method.
#[derive(Default)]
struct Seen {
    checked: Option<Instant>,
    modified: Option<SystemTime>,
}

impl Files {
    fn new(data: &Path, level: LogLevel) -> Self {
        Self {
            data: data.to_owned(),
            seen: Mutex::default(),
            log: Mutex::new(data.join("VasleshKon.log")),
            problems_only: level == LogLevel::Problems,
        }
    }

    fn method_file(&self) -> PathBuf {
        self.data.join(METHOD_FILE)
    }

    fn modified(&self) -> Option<SystemTime> {
        fs::metadata(self.method_file())
            .and_then(|m| m.modified())
            .ok()
    }

    fn save(&self, method: Mode) {
        let mut seen = lock(&self.seen);
        if save_method(&self.data, method).is_ok() {
            seen.modified = self.modified();
        }
    }

    fn reload(&self) -> Option<Mode> {
        let mut seen = lock(&self.seen);
        let recent = |checked: Instant| checked.elapsed() <= RELOAD_INTERVAL;
        if seen.checked.is_some_and(recent) {
            return None;
        }
        seen.checked = Some(Instant::now());
        let modified = self.modified()?;
        if seen.modified == Some(modified) {
            return None;
        }
        seen.modified = Some(modified);
        parse_saved(&fs::read(self.method_file()).ok()?)
    }

    fn log(&self, message: &str) {
        // SAFETY: the structure is plain data and the pointer is valid for the call.
        let time = unsafe {
            let mut time = zeroed();
            GetLocalTime(&mut time);
            time
        };
        let clock = (time.wHour as u8, time.wMinute as u8, time.wSecond as u8);
        if let Some(line) = line(clock, message, self.problems_only) {
            // Holding the lock keeps rotation and other lines apart.
            let _ = append(&lock(&self.log), &line);
        }
    }
}

/// Saves the global method for the next start. A running engine picks it up by itself.
pub(crate) fn save_method(data: &Path, method: Mode) -> io::Result<()> {
    fs::write(data.join(METHOD_FILE), format_saved(method))
}

/// Adds a problem to the log in `data` when no engine is running to do it.
pub fn record(data: &Path, message: &str) {
    // The log view reads whole lines, and a panic message has several.
    let message = message.lines().collect::<Vec<_>>().join(" ");
    Files::new(data, LogLevel::Normal).log(&format!("[!] Service · {message}"));
}

fn append(path: &Path, line: &str) -> io::Result<()> {
    if fs::metadata(path).is_ok_and(|file| file.len() > ROTATE_ABOVE) {
        fs::write(path, recent_half(&fs::read(path)?))?;
    }
    let mut file = OpenOptions::new().append(true).create(true).open(path)?;
    file.write_all(line.as_bytes())
}

type Changed = Box<dyn Fn() + Send + Sync>;

/// Reports added and removed addresses until it is dropped.
struct AddressChanges {
    handle: HANDLE,
    /// Windows holds a pointer to the inner box.
    _changed: Box<Changed>,
}

// SAFETY: the handle is not tied to a thread, and the callback is `Send + Sync`.
unsafe impl Send for AddressChanges {}

impl AddressChanges {
    fn watch(changed: impl Fn() + Send + Sync + 'static) -> io::Result<Self> {
        let changed: Box<Changed> = Box::new(Box::new(changed));
        let context: *const Changed = &*changed;
        let mut handle = null_mut();
        // SAFETY: the context stays valid until the drop below has cancelled the notifications.
        let result = unsafe {
            NotifyUnicastIpAddressChange(
                AF_UNSPEC,
                Some(address_changed),
                context.cast(),
                0,
                &mut handle,
            )
        };
        if result != ERROR_SUCCESS {
            return Err(io::Error::from_raw_os_error(result as i32));
        }
        Ok(Self {
            handle,
            _changed: changed,
        })
    }
}

impl Drop for AddressChanges {
    fn drop(&mut self) {
        // SAFETY: the handle is open. The call waits for running callbacks, so the callback box
        // is no longer used when it is freed after this.
        unsafe { CancelMibChangeNotify2(self.handle) };
    }
}

unsafe extern "system" fn address_changed(
    context: *const c_void,
    _row: *const MIB_UNICASTIPADDRESS_ROW,
    kind: MIB_NOTIFICATION_TYPE,
) {
    // Other notifications report details of an address that stays, such as its lifetime.
    if kind == MibAddInstance || kind == MibDeleteInstance {
        // SAFETY: `watch` passed this pointer and keeps the box alive.
        unsafe { (*context.cast::<Changed>())() };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Next to the test program, because the system folder may be on another drive.
    fn folder(name: &str) -> PathBuf {
        let program = std::env::current_exe().unwrap();
        let folder = program.with_file_name(format!("backend-{name}"));
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn a_method_saved_elsewhere_is_picked_up_once() {
        let folder = folder("method");
        let files = Files::new(&folder, LogLevel::Normal);
        let _ = fs::remove_file(files.method_file());
        let look_again = || lock(&files.seen).checked = None;
        assert_eq!(files.reload(), None);

        // Within ten seconds the file is not even looked at.
        fs::write(files.method_file(), "v9:oob2\r\n").unwrap();
        assert_eq!(files.reload(), None);
        look_again();
        assert_eq!(files.reload(), Some(Mode::Oob2));
        look_again();
        assert_eq!(files.reload(), None);

        // Its own writes are not news.
        files.save(Mode::Multi);
        assert_eq!(fs::read(files.method_file()).unwrap(), b"v9:multi");
        look_again();
        assert_eq!(files.reload(), None);
    }

    #[test]
    fn the_log_rotates_and_can_hide_successes() {
        let folder = folder("log");
        let path = folder.join("VasleshKon.log");
        let _ = fs::remove_file(&path);
        let files = Files::new(&folder, LogLevel::Problems);
        files.log("[+] hidden");
        files.log("[+] VasleshKon 3 started");
        files.log("[!] problem ·");
        let text = fs::read_to_string(&path).unwrap();
        let lines: Vec<_> = text.lines().map(|line| &line[9..]).collect();
        assert_eq!(lines, ["[+] VasleshKon 3 started", "[!] problem ·"]);

        let line = "00:00:00 [i] old\r\n";
        fs::write(&path, line.repeat(ROTATE_ABOVE as usize / line.len() + 1)).unwrap();
        files.log("[!] new");
        let text = fs::read_to_string(&path).unwrap();
        assert!((ROTATE_ABOVE / 2 - 100..ROTATE_ABOVE / 2 + 100).contains(&(text.len() as u64)));
        assert!(text.starts_with(line) && text.ends_with("[!] new\r\n"));
    }

    #[test]
    fn a_log_that_cannot_be_written_is_ignored() {
        let missing = folder("none").join("missing");
        Files::new(&missing, LogLevel::Normal).log("[i] lost");
        assert!(!missing.exists());
    }

    #[test]
    fn address_notifications_start_and_stop() {
        for _ in 0..100 {
            drop(AddressChanges::watch(|| {}).unwrap());
        }
    }

    #[test]
    fn only_new_and_removed_addresses_count() {
        let count = Arc::new(Mutex::new(0));
        let counter = count.clone();
        let changed: Changed = Box::new(move || *lock(&counter) += 1);
        for kind in 0..=3 {
            // SAFETY: the context is what `watch` would pass.
            unsafe { address_changed((&raw const changed).cast(), std::ptr::null(), kind) };
        }
        assert_eq!(*lock(&count), 2);
    }
}
