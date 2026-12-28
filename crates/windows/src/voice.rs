//! Direct first. Only a failed Discord media destination needs an active filter.
pub use crate::voice_watch::watch_cli;
pub(crate) use crate::voice_watch::watch_desktop;
use std::{
    ffi::{CString, c_char, c_void},
    fs::File,
    io::{self, Read},
    net::SocketAddrV4,
    os::windows::{ffi::OsStrExt, fs::OpenOptionsExt},
    path::Path,
    ptr::null_mut,
    thread,
    time::Duration,
};
use vk_core::voice::normalize_priority;
use windows_sys::Win32::{
    Foundation::{ERROR_INSUFFICIENT_BUFFER, FreeLibrary, HANDLE, HMODULE, INVALID_HANDLE_VALUE},
    NetworkManagement::IpHelper::{GetExtendedUdpTable, UDP_TABLE_OWNER_PID},
    System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
};

pub(crate) fn ports() -> io::Result<Vec<u16>> {
    let apps = crate::observe::process_list(false)
        .map_err(|_| io::Error::other("Cannot read the process list"))?;
    let discord = |pid| {
        apps.iter().any(|p| {
            p.pid == pid
                && ["Discord", "DiscordPTB", "DiscordCanary"]
                    .iter()
                    .any(|name| p.name.eq_ignore_ascii_case(name))
        })
    };
    let mut buf = vec![0u32; 4096];
    loop {
        let mut size = (buf.len() * 4) as u32;
        // SAFETY: writable DWORD buffer for an IPv4 owner-PID table (count + triples).
        let err = unsafe {
            GetExtendedUdpTable(
                buf.as_mut_ptr().cast(),
                &mut size,
                0,
                2,
                UDP_TABLE_OWNER_PID,
                0,
            )
        };
        if err == ERROR_INSUFFICIENT_BUFFER && (size as usize) > buf.len() * 4 && size < 16_000_000
        {
            buf.resize((size as usize).div_ceil(4), 0);
            continue;
        }
        if err != 0 {
            return Err(io::Error::from_raw_os_error(err as i32));
        }
        break;
    }
    let rows = || buf[1..].as_chunks::<3>().0.iter().take(buf[0] as usize);
    let mut result: Vec<_> = rows()
        .filter(|r| discord(r[2]) && !rows().any(|x| x[1] == r[1] && x[2] != r[2]))
        .map(|r| u16::from_be(r[1] as u16))
        .filter(|port| *port >= 1024)
        .collect();
    result.sort_unstable();
    result.dedup();
    Ok(result)
}

fn filter(peer: SocketAddrV4, ports: &[u16]) -> io::Result<CString> {
    if ports.is_empty() || ports.len() > 64 {
        return Err(io::Error::other(
            "No unique Discord UDP socket or too many sockets",
        ));
    }
    let sources = ports
        .iter()
        .map(|port| format!("udp.SrcPort == {port}"))
        .collect::<Vec<_>>()
        .join(" or ");
    CString::new(format!("outbound and !loopback and !impostor and ip and udp and ip.HdrLength == 5 and ((ip.TOS >= 136 and ip.TOS <= 139) or (ip.TOS >= 144 and ip.TOS <= 147) or (ip.TOS >= 152 and ip.TOS <= 155) or (ip.TOS >= 184 and ip.TOS <= 187)) and ip.DstAddr == {} and udp.DstPort == {} and ({sources})",peer.ip(),peer.port())).map_err(io::Error::other)
}

// WinDivert 2.2 WINDIVERT_ADDRESS is 80 bytes with 64-bit alignment.
type Address = [u64; 10];
type Open = unsafe extern "C" fn(*const c_char, i32, i16, u64) -> HANDLE;
type Recv = unsafe extern "C" fn(HANDLE, *mut c_void, u32, *mut u32, *mut Address) -> i32;
type SendPacket = unsafe extern "C" fn(HANDLE, *const c_void, u32, *mut u32, *const Address) -> i32;
type Calc = unsafe extern "C" fn(*mut c_void, u32, *mut Address, u64) -> i32;
type Eval = unsafe extern "C" fn(*const c_char, *const c_void, u32, *const Address) -> i32;
type Shutdown = unsafe extern "C" fn(HANDLE, i32) -> i32;
type Close = unsafe extern "C" fn(HANDLE) -> i32;

struct Module(HMODULE);
impl Drop for Module {
    fn drop(&mut self) {
        // SAFETY: the module is released once, after all calls finish.
        unsafe {
            FreeLibrary(self.0);
        }
    }
}

pub struct Driver {
    _module: Module,
    _files: [File; 2],
    open: Open,
    recv: Recv,
    send: SendPacket,
    calc: Calc,
    eval: Eval,
    shutdown: Shutdown,
    close: Close,
}

fn pinned(path: &Path, hash: &str) -> io::Result<File> {
    let mut f = File::options().read(true).share_mode(1).open(path)?;
    let mut bytes = Vec::new();
    (&mut f).take(1024 * 1024).read_to_end(&mut bytes)?;
    if crate::package::sha256(&bytes)? != hash {
        return Err(io::Error::other("WinDivert file hash mismatch"));
    }
    Ok(f)
}

impl Driver {
    pub fn load() -> io::Result<Self> {
        let root = std::env::current_exe()?.with_file_name("voice");
        let path = root.join("WinDivert.dll");
        let files = [
            pinned(
                &path,
                "c1e060ee19444a259b2162f8af0f3fe8c4428a1c6f694dce20de194ac8d7d9a2",
            )?,
            pinned(
                &root.join("WinDivert64.sys"),
                "8da085332782708d8767bcace5327a6ec7283c17cfb85e40b03cd2323a90ddc2",
            )?,
        ];
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: absolute, NUL-terminated filename. Only system dependencies are searched.
        let h = unsafe { LoadLibraryExW(wide.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
        if h.is_null() {
            return Err(io::Error::last_os_error());
        }
        let module = Module(h);
        macro_rules! symbol {
            ($name:literal,$ty:ty) => {{
                // SAFETY: these exports and x64 signatures match the pinned WinDivert header.
                let raw = unsafe { GetProcAddress(h, $name.as_ptr().cast()) }
                    .ok_or_else(io::Error::last_os_error)?;
                unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, $ty>(raw) }
            }};
        }
        Ok(Self {
            _module: module,
            _files: files,
            open: symbol!(c"WinDivertOpen", Open),
            recv: symbol!(c"WinDivertRecv", Recv),
            send: symbol!(c"WinDivertSend", SendPacket),
            calc: symbol!(c"WinDivertHelperCalcChecksums", Calc),
            eval: symbol!(c"WinDivertHelperEvalFilter", Eval),
            shutdown: symbol!(c"WinDivertShutdown", Shutdown),
            close: symbol!(c"WinDivertClose", Close),
        })
    }

    /// Run the filter against synthetic packets in memory. No handle or driver installation.
    pub fn check(&self) -> io::Result<()> {
        let peer = SocketAddrV4::new([192, 0, 2, 2].into(), 19304);
        let rule = filter(peer, &[50001])?;
        let mut packet = [0u8; 32];
        packet[..4].copy_from_slice(&[0x45, 186, 0, 32]);
        packet[8..10].copy_from_slice(&[64, 17]);
        packet[12..20].copy_from_slice(&[192, 0, 2, 1, 192, 0, 2, 2]);
        packet[20..22].copy_from_slice(&50001u16.to_be_bytes());
        packet[22..24].copy_from_slice(&peer.port().to_be_bytes());
        packet[25] = 12;
        let mut addr = [0; 10];
        addr[1] = 1 << 17;
        // SAFETY: both native helpers use the supplied packet length and address storage.
        let matches = |p: &[u8], a: &Address| unsafe {
            (self.eval)(rule.as_ptr(), p.as_ptr().cast(), p.len() as u32, a) != 0
        };
        for dscp in [0, 8, 32, 34, 36, 38, 46, 48] {
            let mut probe = packet;
            probe[1] = dscp << 2;
            if matches(&probe, &addr) != matches!(dscp, 34 | 36 | 38 | 46) {
                return Err(io::Error::other("Unexpected WinDivert QoS match"));
            }
        }
        let mut other = packet;
        other[21] ^= 1;
        if !matches(&packet, &addr)
            || matches(&other, &addr)
            || matches(&packet, &[0; 10])
            || !normalize_priority(&mut packet, peer, &[50001])
            || unsafe { (self.calc)(packet.as_mut_ptr().cast(), 32, &mut addr, 0) } == 0
            || packet[1] != 2
            || matches(&packet, &addr)
        {
            return Err(io::Error::other("WinDivert self-test failed"));
        }
        Ok(())
    }

    pub fn trial(&self, peer: SocketAddrV4) -> io::Result<u64> {
        let started = std::time::Instant::now();
        self.run_until(peer, ports()?, move || {
            started.elapsed() >= Duration::from_secs(60)
        })
    }

    pub(crate) fn run_until(
        &self,
        peer: SocketAddrV4,
        sources: Vec<u16>,
        finished: impl Fn() -> bool + Send,
    ) -> io::Result<u64> {
        let rule = filter(peer, &sources)?;
        if !crate::setup::is_elevated()? {
            return Err(io::Error::other("Run voice-qos as Administrator"));
        }
        // SAFETY: WinDivert copies the compiled filter during Open. Only the scoped IPv4 media priorities match.
        let handle = unsafe { (self.open)(rule.as_ptr(), 0, 0, 0) };
        if handle == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let shutdown = self.shutdown;
        let raw = handle as usize;
        let outcome = thread::scope(|s| {
            let (stop, done) = std::sync::mpsc::channel::<()>();
            let owners = &sources;
            let watcher = thread::Builder::new().spawn_scoped(s, move || {
                loop {
                    if done.recv_timeout(Duration::from_millis(350))
                        != Err(std::sync::mpsc::RecvTimeoutError::Timeout)
                    {
                        return;
                    }
                    if finished() || !ports().is_ok_and(|active| &active == owners) {
                        break;
                    }
                }
                // SAFETY: shutdown wakes the receiver. Close happens after the scoped join.
                unsafe {
                    shutdown(raw as HANDLE, 1);
                }
            })?;
            let result = self.relay(handle, peer, &sources);
            let _ = stop.send(());
            watcher
                .join()
                .map_err(|_| io::Error::other("Voice timer stopped"))?;
            result
        });
        // SAFETY: all users are finished with this handle.
        unsafe {
            (self.close)(handle);
        }
        outcome
    }

    fn relay(&self, h: HANDLE, peer: SocketAddrV4, sources: &[u16]) -> io::Result<u64> {
        let mut buf = vec![0u8; 65535];
        let mut count = 0;
        loop {
            let mut addr = [0; 10];
            let mut n = 0;
            // SAFETY: the handle is open and the output buffers are sized per WinDivertRecv.
            if unsafe {
                (self.recv)(
                    h,
                    buf.as_mut_ptr().cast(),
                    buf.len() as u32,
                    &mut n,
                    &mut addr,
                )
            } == 0
            {
                let err = io::Error::last_os_error();
                if err.raw_os_error() == Some(232) {
                    return Ok(count);
                }
                return Err(err);
            }
            let packet = &mut buf[..n as usize];
            let old = packet
                .get(..28)
                .and_then(|bytes| <[u8; 28]>::try_from(bytes).ok());
            if let Some(original) = old
                && normalize_priority(packet, peer, sources)
            {
                let saved = addr;
                // SAFETY: only the in-bounds IPv4 and UDP header fields may be updated.
                if unsafe { (self.calc)(packet.as_mut_ptr().cast(), n, &mut addr, 0) } != 0 {
                    count += 1;
                } else {
                    packet[..28].copy_from_slice(&original);
                    addr = saved;
                }
            }
            // SAFETY: same length and direction supplied by Recv. Never retain the payload.
            if unsafe { (self.send)(h, packet.as_ptr().cast(), n, null_mut(), &addr) } == 0 {
                return Err(io::Error::last_os_error());
            }
        }
    }
}
