use std::ffi::c_void;
use std::fs;
use std::io::ErrorKind;
use std::mem::{size_of, zeroed};
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV6};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use vk_core::ports::Observer;
use vk_core::status::{
    Adapter, DnsRule, Fact, Facts, Listener, Process, ProxyService, Unreadable, WindowsService,
};
use windows_sys::Wdk::System::Threading::{
    NtQueryInformationProcess, ProcessCommandLineInformation,
};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::NetworkManagement::IpHelper::*;
use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6, AF_UNSPEC, SOCKADDR_IN};
use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::Services::*;
use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

/// The policy key holds rules from Group Policy, in the same format.
const DNS_RULE_KEYS: [&str; 2] = [
    r"SYSTEM\CurrentControlSet\Services\Dnscache\Parameters\DnsPolicyConfig",
    r"SOFTWARE\Policies\Microsoft\Windows NT\DNSClient\DnsPolicyConfig",
];
const TASK_KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Schedule\TaskCache\Tree";

/// Below the program folder. Only administrators may write it, but everyone may read it.
pub const SETUP_JOURNAL: &str = r"Setup\journal.txt";

/// Only the portable ZIP has this file.
const PORTABLE: &str = "portable.txt";

/// The folder of this program, if it came from a portable ZIP.
fn portable_folder() -> Option<PathBuf> {
    let folder = std::env::current_exe().ok()?.parent()?.to_owned();
    folder.join(PORTABLE).is_file().then_some(folder)
}

/// Reads the live machine with query rights only. Works without elevation.
pub struct WindowsObserver {
    pub install_dir: PathBuf,
    pub system_root: PathBuf,
    pub service_name: String,
    pub legacy_task_name: String,
}

impl WindowsObserver {
    pub fn from_env() -> Result<Self, std::env::VarError> {
        Ok(Self {
            install_dir: Path::new(&std::env::var("ProgramFiles")?).join("VasleshKon"),
            system_root: std::env::var("SystemRoot")?.into(),
            service_name: "VasleshKonProxy".into(),
            legacy_task_name: "VasleshKon".into(),
        })
    }

    /// The folder the setup copies the package to.
    fn app(&self) -> PathBuf {
        self.install_dir.join("App")
    }

    /// A portable copy made the installation, so nobody expects it to stay.
    pub fn portable_installed(&self) -> bool {
        self.app().join(PORTABLE).is_file()
    }

    /// Also true for a window from a portable ZIP while nothing is installed.
    pub fn portable(&self) -> bool {
        self.portable_installed() || (!self.app().exists() && portable_folder().is_some())
    }

    /// Where a portable copy keeps its choices while nothing is installed.
    pub fn portable_config(&self) -> Option<PathBuf> {
        portable_folder().map(|folder| folder.join("settings.conf"))
    }

    fn config(&self) -> Fact<Option<String>> {
        match (
            read_text(&self.install_dir.join("service.conf"))?,
            self.portable_config(),
        ) {
            (None, Some(saved)) if self.portable() => read_text(&saved),
            (config, _) => Ok(config),
        }
    }

    fn legacy_task(&self) -> Fact<Option<String>> {
        // A leftover file without a registration is not a task.
        let key = format!(r"{TASK_KEY}\{}", self.legacy_task_name);
        if matches!(Key::open(&key), Ok(None)) {
            return Ok(None);
        }
        let file = self.system_root.join(r"System32\Tasks");
        let xml = read_text(&file.join(&self.legacy_task_name))?;
        Ok(xml.map(|xml| task_arguments(&xml)))
    }
}

impl Observer for WindowsObserver {
    fn observe(&self) -> Facts {
        let exe = self.install_dir.join("VasleshKon-service.exe");
        let exe_present = is_file(&exe);
        Facts {
            expected_exe: exe.to_string_lossy().into_owned(),
            service: proxy_service(&self.service_name),
            exe_present,
            config: self.config(),
            hosts: read_text(&self.system_root.join(r"System32\drivers\etc\hosts"))
                .map(Option::unwrap_or_default),
            dns_rules: dns_rules(),
            adapters: adapters(),
            listeners: listeners(),
            processes: processes(),
            windows_services: windows_services(),
            running_drivers: running_drivers(),
            legacy_task: self.legacy_task(),
            // Removal keeps the data folder, so the file alone proves nothing.
            learned_method: exe_present.and_then(|present| match present {
                true => read_text(&self.install_dir.join(r"Data\VasleshKon-strategy.txt")),
                false => Ok(None),
            }),
            setup_journal: read_text(&self.install_dir.join(SETUP_JOURNAL)),
        }
    }
}

fn is_file(path: &Path) -> Fact<bool> {
    match fs::metadata(path) {
        Ok(metadata) => Ok(metadata.is_file()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(_) => Err(Unreadable),
    }
}

/// `None` when the file is missing. Core looks for ASCII only, so other bytes may be replaced.
fn read_text(path: &Path) -> Fact<Option<String>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(decode(&bytes))),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(_) => Err(Unreadable),
    }
}

fn decode(bytes: &[u8]) -> String {
    match bytes {
        [0xff, 0xfe, utf16 @ ..] => {
            let units = utf16.as_chunks().0.iter().map(|&b| u16::from_le_bytes(b));
            String::from_utf16_lossy(&units.collect::<Vec<_>>())
        }
        [0xef, 0xbb, 0xbf, utf8 @ ..] | utf8 => String::from_utf8_lossy(utf8).into_owned(),
    }
}

/// Arguments of the first action in a task definition.
fn task_arguments(xml: &str) -> String {
    let first = xml.split_once("<Exec>").map_or("", |(_, rest)| rest);
    let first = first.split_once("</Exec>").map_or("", |(exec, _)| exec);
    let arguments = first.split_once("<Arguments>").map_or("", |(_, rest)| rest);
    let arguments = arguments.split_once("</Arguments>").map_or("", |(a, _)| a);
    arguments
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// # Safety
/// `text` is null or points to a null-terminated UTF-16 string.
unsafe fn from_wide(text: *const u16) -> String {
    if text.is_null() {
        return String::new();
    }
    // SAFETY: the caller guarantees a terminator, so every unit up to it is readable.
    let units = unsafe {
        let len = (0..).take_while(|&i| *text.add(i) != 0).count();
        std::slice::from_raw_parts(text, len)
    };
    String::from_utf16_lossy(units)
}

fn last_error() -> WIN32_ERROR {
    // SAFETY: no preconditions.
    unsafe { GetLastError() }
}

/// Runs a query that reports the size it needs, until the buffer fits.
/// `query` gets the buffer and its size in bytes, and returns a Win32 error code.
/// The buffer is aligned for every structure read here.
fn query_buffer(mut query: impl FnMut(*mut u8, &mut u32) -> WIN32_ERROR) -> Result<Vec<u64>, u32> {
    let mut size = 16 * 1024;
    // The answer can grow between two calls.
    for _ in 0..8 {
        let mut buffer = vec![0u64; size / 8];
        let mut bytes = size as u32;
        match query(buffer.as_mut_ptr().cast(), &mut bytes) {
            ERROR_SUCCESS => return Ok(buffer),
            ERROR_INSUFFICIENT_BUFFER | ERROR_BUFFER_OVERFLOW | ERROR_MORE_DATA => {
                size = (bytes as usize).max(size).next_multiple_of(8) + 4096;
            }
            error => return Err(error),
        }
    }
    Err(ERROR_INSUFFICIENT_BUFFER)
}

struct ServiceHandle(SC_HANDLE);

impl Drop for ServiceHandle {
    fn drop(&mut self) {
        // SAFETY: this value owns an open handle.
        unsafe { CloseServiceHandle(self.0) };
    }
}

fn open_manager(access: u32) -> Fact<ServiceHandle> {
    // SAFETY: null names select the local machine and its active database.
    let handle = unsafe { OpenSCManagerW(null(), null(), access) };
    if handle.is_null() {
        return Err(Unreadable);
    }
    Ok(ServiceHandle(handle))
}

/// `None` when no such service is registered.
fn open_service(manager: &ServiceHandle, name: &str, access: u32) -> Fact<Option<ServiceHandle>> {
    let name = wide(name);
    // SAFETY: the manager handle is open and the name is null-terminated.
    let handle = unsafe { OpenServiceW(manager.0, name.as_ptr(), access) };
    if !handle.is_null() {
        return Ok(Some(ServiceHandle(handle)));
    }
    match last_error() {
        ERROR_SERVICE_DOES_NOT_EXIST => Ok(None),
        _ => Err(Unreadable),
    }
}

struct ServiceConfig {
    path: String,
    account: String,
    start_type: SERVICE_START_TYPE,
}

fn service_config(service: &ServiceHandle) -> Fact<ServiceConfig> {
    // 8 KiB is the documented maximum. The call rejects a larger buffer.
    let mut buffer = [0u64; 1024];
    let size = size_of_val(&buffer) as u32;
    // SAFETY: the handle is open and `size` is the size of the buffer.
    let ok = unsafe { QueryServiceConfigW(service.0, buffer.as_mut_ptr().cast(), size, &mut 0) };
    if ok == 0 {
        return Err(Unreadable);
    }
    // SAFETY: the query succeeded, so the buffer starts with the structure and holds its strings.
    unsafe {
        let config = &*buffer.as_ptr().cast::<QUERY_SERVICE_CONFIGW>();
        Ok(ServiceConfig {
            path: from_wide(config.lpBinaryPathName),
            account: from_wide(config.lpServiceStartName),
            start_type: config.dwStartType,
        })
    }
}

pub(crate) fn proxy_service(name: &str) -> Fact<Option<ProxyService>> {
    let manager = open_manager(SC_MANAGER_CONNECT)?;
    let access = SERVICE_QUERY_CONFIG | SERVICE_QUERY_STATUS;
    let Some(service) = open_service(&manager, name, access)? else {
        return Ok(None);
    };
    let config = service_config(&service)?;
    // SAFETY: the structure is plain data and the size passed is its own.
    let (ok, status) = unsafe {
        let mut status: SERVICE_STATUS_PROCESS = zeroed();
        let size = size_of::<SERVICE_STATUS_PROCESS>() as u32;
        let target = (&raw mut status).cast();
        let ok = QueryServiceStatusEx(service.0, SC_STATUS_PROCESS_INFO, target, size, &mut 0);
        (ok, status)
    };
    if ok == 0 {
        return Err(Unreadable);
    }
    Ok(Some(ProxyService {
        path: config.path,
        account: config.account,
        auto_start: config.start_type == SERVICE_AUTO_START,
        demand_start: config.start_type == SERVICE_DEMAND_START,
        running: status.dwCurrentState == SERVICE_RUNNING,
        pid: status.dwProcessId,
    }))
}

/// Registered services or drivers. `disabled` is left false.
fn list_services(
    manager: &ServiceHandle,
    kind: ENUM_SERVICE_TYPE,
    state: ENUM_SERVICE_STATE,
) -> Fact<Vec<WindowsService>> {
    let mut services = Vec::new();
    let mut buffer = vec![0u64; 8 * 1024];
    let mut resume = 0;
    loop {
        let (mut needed, mut count) = (0, 0);
        // SAFETY: the handle is open and the size matches the buffer.
        let ok = unsafe {
            EnumServicesStatusExW(
                manager.0,
                SC_ENUM_PROCESS_INFO,
                kind,
                state,
                buffer.as_mut_ptr().cast(),
                (buffer.len() * 8) as u32,
                &mut needed,
                &mut count,
                &mut resume,
                null(),
            )
        };
        let more = ok == 0;
        if more && (last_error() != ERROR_MORE_DATA || count == 0) {
            return Err(Unreadable);
        }
        // SAFETY: the call wrote `count` entries, whose strings are in the same buffer.
        unsafe {
            let entries = buffer.as_ptr().cast::<ENUM_SERVICE_STATUS_PROCESSW>();
            for entry in std::slice::from_raw_parts(entries, count as usize) {
                services.push(WindowsService {
                    name: from_wide(entry.lpServiceName),
                    display_name: from_wide(entry.lpDisplayName),
                    pid: entry.ServiceStatusProcess.dwProcessId,
                    running: entry.ServiceStatusProcess.dwCurrentState == SERVICE_RUNNING,
                    disabled: false,
                });
            }
        }
        if !more {
            return Ok(services);
        }
    }
}

fn windows_services() -> Fact<Vec<WindowsService>> {
    let manager = open_manager(SC_MANAGER_CONNECT | SC_MANAGER_ENUMERATE_SERVICE)?;
    let mut services = list_services(&manager, SERVICE_WIN32, SERVICE_STATE_ALL)?;
    for service in &mut services {
        // A few services hide their start type. Reporting one as enabled shows a possible
        // conflict instead of hiding it.
        let handle = open_service(&manager, &service.name, SERVICE_QUERY_CONFIG);
        let config = handle.ok().flatten().map(|h| service_config(&h));
        service.disabled = matches!(config, Some(Ok(c)) if c.start_type == SERVICE_DISABLED);
    }
    Ok(services)
}

fn running_drivers() -> Fact<Vec<String>> {
    let manager = open_manager(SC_MANAGER_CONNECT | SC_MANAGER_ENUMERATE_SERVICE)?;
    let drivers = list_services(&manager, SERVICE_DRIVER, SERVICE_ACTIVE)?;
    let running = drivers.into_iter().filter(|d| d.running);
    Ok(running.map(|d| d.name).collect())
}

struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: this value owns an open key.
        unsafe { RegCloseKey(self.0) };
    }
}

impl Key {
    /// Opens a key under HKEY_LOCAL_MACHINE. `None` when it is missing.
    fn open(path: &str) -> Fact<Option<Self>> {
        let path = wide(path);
        let mut key = null_mut();
        // SAFETY: the path is null-terminated and `key` receives the handle.
        match unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, path.as_ptr(), 0, KEY_READ, &mut key) } {
            ERROR_SUCCESS => Ok(Some(Self(key))),
            ERROR_FILE_NOT_FOUND => Ok(None),
            _ => Err(Unreadable),
        }
    }

    fn subkeys(&self) -> Fact<Vec<String>> {
        let mut names = Vec::new();
        loop {
            // Key names are limited to 255 characters.
            let mut name = [0u16; 256];
            let mut len = name.len() as u32;
            // SAFETY: the key is open and `len` is the size of the buffer.
            let result = unsafe {
                RegEnumKeyExW(
                    self.0,
                    names.len() as u32,
                    name.as_mut_ptr(),
                    &mut len,
                    null(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                )
            };
            match result {
                ERROR_SUCCESS => names.push(String::from_utf16_lossy(&name[..len as usize])),
                ERROR_NO_MORE_ITEMS => return Ok(names),
                _ => return Err(Unreadable),
            }
        }
    }

    /// Empty when the value is missing or is not text.
    fn text(&self, subkey: &str, value: &str) -> Fact<String> {
        let (subkey, value) = (wide(subkey), wide(value));
        let result = query_buffer(|buffer, bytes| {
            // SAFETY: the key is open, both names are null-terminated and `bytes` is the size.
            unsafe {
                RegGetValueW(
                    self.0,
                    subkey.as_ptr(),
                    value.as_ptr(),
                    RRF_RT_REG_SZ,
                    null_mut(),
                    buffer.cast(),
                    bytes,
                )
            }
        });
        match result {
            // SAFETY: RegGetValueW always terminates the string.
            Ok(buffer) => Ok(unsafe { from_wide(buffer.as_ptr().cast()) }),
            Err(ERROR_FILE_NOT_FOUND | ERROR_UNSUPPORTED_TYPE) => Ok(String::new()),
            Err(_) => Err(Unreadable),
        }
    }
}

/// The edition and release of Windows and the kind of processor. An empty part could not be read.
pub(crate) fn windows_edition() -> (String, String) {
    let read = |key: &str, value: &str| {
        let key = Key::open(key).ok().flatten();
        key.and_then(|key| key.text("", value).ok())
            .unwrap_or_default()
    };
    let windows = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    let edition = ["EditionID", "DisplayVersion", "InstallationType"].map(|v| read(windows, v));
    // The variable of this process would name the processor that Windows pretends to have.
    let machine = r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment";
    (
        edition.join(" ").trim().to_owned(),
        read(machine, "PROCESSOR_ARCHITECTURE"),
    )
}

pub(crate) fn dns_rules() -> Fact<Vec<DnsRule>> {
    let mut rules = Vec::new();
    for path in DNS_RULE_KEYS {
        rules.extend(dns_rules_in(path)?);
    }
    Ok(rules)
}

fn dns_rules_in(path: &str) -> Fact<Vec<DnsRule>> {
    let Some(key) = Key::open(path)? else {
        return Ok(Vec::new());
    };
    let names = key.subkeys()?.into_iter();
    names
        .map(|name| {
            Ok(DnsRule {
                comment: key.text(&name, "Comment")?,
                display_name: key.text(&name, "DisplayName")?,
            })
        })
        .collect()
}

fn adapters() -> Fact<Vec<Adapter>> {
    let flags = GAA_FLAG_SKIP_UNICAST | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST;
    let result = query_buffer(|buffer, bytes| {
        // SAFETY: the buffer holds `bytes` bytes and is aligned for the structure.
        unsafe { GetAdaptersAddresses(AF_UNSPEC.into(), flags, null(), buffer.cast(), bytes) }
    });
    let buffer = match result {
        Ok(buffer) => buffer,
        Err(ERROR_NO_DATA) => return Ok(Vec::new()),
        Err(_) => return Err(Unreadable),
    };
    let mut adapters = Vec::new();
    // SAFETY: the call succeeded, so both linked lists and all strings stay inside the buffer,
    // and each socket address has the layout its family names.
    unsafe {
        let mut next = buffer.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        while let Some(adapter) = next.as_ref() {
            next = adapter.Next;
            let mut ipv4_dns = Vec::new();
            let mut server = adapter.FirstDnsServerAddress;
            while let Some(entry) = server.as_ref() {
                server = entry.Next;
                let address = entry.Address.lpSockaddr;
                if (*address).sa_family == AF_INET {
                    let address = (*address.cast::<SOCKADDR_IN>()).sin_addr.S_un.S_addr;
                    ipv4_dns.push(Ipv4Addr::from(address.to_ne_bytes()));
                }
            }
            let mut row: MIB_IF_ROW2 = zeroed();
            row.InterfaceLuid = adapter.Luid;
            if GetIfEntry2(&mut row) != ERROR_SUCCESS {
                return Err(Unreadable);
            }
            adapters.push(Adapter {
                name: from_wide(adapter.FriendlyName),
                description: from_wide(adapter.Description),
                up: adapter.OperStatus == IfOperStatusUp,
                // The first flag is HardwareInterface.
                hardware: row.InterfaceAndOperStatusFlags._bitfield & 1 != 0,
                ipv4_dns,
            });
        }
    }
    Ok(adapters)
}

/// Listening sockets of one address family.
fn tcp_table(family: u16) -> Result<Vec<u64>, u32> {
    query_buffer(|buffer, bytes| {
        let class = TCP_TABLE_OWNER_PID_LISTENER;
        // SAFETY: the buffer holds `bytes` bytes.
        unsafe { GetExtendedTcpTable(buffer.cast(), bytes, 0, family.into(), class, 0) }
    })
}

/// # Safety
/// `buffer` starts with a row count, followed by that many rows of type `T` at `offset`.
unsafe fn table_rows<T>(buffer: &[u64], offset: usize) -> &[T] {
    let start = buffer.as_ptr().cast::<u8>();
    // SAFETY: guaranteed by the caller. The buffer outlives the returned slice.
    unsafe {
        let count = *start.cast::<u32>() as usize;
        std::slice::from_raw_parts(start.add(offset).cast(), count)
    }
}

pub(crate) fn listeners() -> Fact<Vec<Listener>> {
    // Ports are stored in network order in the low 16 bits.
    let port = |raw: u32| u16::from_be(raw as u16);
    let mut listeners = Vec::new();

    let buffer = tcp_table(AF_INET).map_err(|_| Unreadable)?;
    let offset = std::mem::offset_of!(MIB_TCPTABLE_OWNER_PID, table);
    // SAFETY: a successful IPv4 query fills this table type.
    for row in unsafe { table_rows::<MIB_TCPROW_OWNER_PID>(&buffer, offset) } {
        let ip = Ipv4Addr::from(row.dwLocalAddr.to_ne_bytes());
        listeners.push(Listener {
            address: SocketAddr::from((ip, port(row.dwLocalPort))),
            pid: row.dwOwningPid,
        });
    }

    let buffer = match tcp_table(AF_INET6) {
        Ok(buffer) => buffer,
        // Windows without an IPv6 stack.
        Err(ERROR_NOT_SUPPORTED) => return Ok(listeners),
        Err(_) => return Err(Unreadable),
    };
    let offset = std::mem::offset_of!(MIB_TCP6TABLE_OWNER_PID, table);
    // SAFETY: a successful IPv6 query fills this table type.
    for row in unsafe { table_rows::<MIB_TCP6ROW_OWNER_PID>(&buffer, offset) } {
        let ip = Ipv6Addr::from(row.ucLocalAddr);
        let scope = u32::from_be(row.dwLocalScopeId);
        listeners.push(Listener {
            address: SocketAddrV6::new(ip, port(row.dwLocalPort), 0, scope).into(),
            pid: row.dwOwningPid,
        });
    }
    Ok(listeners)
}

/// Every process by name, then PID, like Get-Process.
fn processes() -> Fact<Vec<Process>> {
    // SAFETY: no pointers are passed.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return Err(Unreadable);
    }
    // SAFETY: the snapshot handle is valid and has no other owner.
    let snapshot = unsafe { OwnedHandle::from_raw_handle(snapshot) };
    // SAFETY: the structure is plain data.
    let mut entry: PROCESSENTRY32W = unsafe { zeroed() };
    entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;

    let mut processes = Vec::new();
    // SAFETY: the snapshot is open and `dwSize` is set, for this call and the one below.
    let mut more = unsafe { Process32FirstW(snapshot.as_raw_handle(), &mut entry) };
    while more != 0 {
        let pid = entry.th32ProcessID;
        // SAFETY: the system terminates the name.
        let image = unsafe { from_wide(entry.szExeFile.as_ptr()) };
        let is_powershell = image.eq_ignore_ascii_case("powershell.exe");
        let name = match image
            .len()
            .checked_sub(4)
            .and_then(|at| image.split_at_checked(at))
        {
            _ if pid == 0 => "Idle".into(),
            Some((stem, extension)) if extension.eq_ignore_ascii_case(".exe") => stem.into(),
            _ => image,
        };
        processes.push(Process {
            name,
            pid,
            command_line: match is_powershell {
                true => command_line(pid),
                false => Ok(String::new()),
            },
        });
        // SAFETY: see above.
        more = unsafe { Process32NextW(snapshot.as_raw_handle(), &mut entry) };
    }
    if last_error() != ERROR_NO_MORE_FILES {
        return Err(Unreadable);
    }
    processes.sort_by_cached_key(|p| (p.name.to_lowercase(), p.pid));
    Ok(processes)
}

fn command_line(pid: u32) -> Fact<String> {
    // SAFETY: no pointers are passed.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return Err(Unreadable);
    }
    // SAFETY: the process handle is valid and has no other owner.
    let process = unsafe { OwnedHandle::from_raw_handle(process) };
    let buffer = query_buffer(|buffer, bytes| {
        // SAFETY: the handle is open and the buffer holds `bytes` bytes.
        let status = unsafe {
            NtQueryInformationProcess(
                process.as_raw_handle(),
                ProcessCommandLineInformation,
                buffer.cast::<c_void>(),
                *bytes,
                bytes,
            )
        };
        match status {
            STATUS_SUCCESS => ERROR_SUCCESS,
            STATUS_INFO_LENGTH_MISMATCH | STATUS_BUFFER_TOO_SMALL | STATUS_BUFFER_OVERFLOW => {
                ERROR_INSUFFICIENT_BUFFER
            }
            _ => ERROR_ACCESS_DENIED,
        }
    })
    .map_err(|_| Unreadable)?;
    // SAFETY: the query succeeded, so the buffer starts with the string header and holds its text.
    let units = unsafe {
        let text = &*buffer.as_ptr().cast::<UNICODE_STRING>();
        if text.Buffer.is_null() {
            return Ok(String::new());
        }
        std::slice::from_raw_parts(text.Buffer, usize::from(text.Length) / 2)
    };
    Ok(String::from_utf16_lossy(units))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_marked_installation_is_portable() {
        let root = std::env::current_exe()
            .unwrap()
            .with_file_name("portable-test");
        let _ = fs::remove_dir_all(&root);
        let observer = WindowsObserver {
            install_dir: root.clone(),
            ..WindowsObserver::from_env().unwrap()
        };
        assert!(!observer.portable(), "this program has no marker");
        fs::create_dir_all(root.join("App")).unwrap();
        assert!(!observer.portable());
        fs::write(root.join("App").join(PORTABLE), "").unwrap();
        assert!(observer.portable() && observer.portable_installed());
        fs::remove_dir_all(&root).unwrap();
    }

    /// Stands in for rules, which cannot be created on a development machine.
    /// Installed programs use the same shape: one subkey each, with a DisplayName.
    #[test]
    fn reads_display_names_from_subkeys() {
        let path = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";
        let entries = dns_rules_in(path).unwrap();
        let subkeys = Key::open(path).unwrap().unwrap().subkeys().unwrap();
        assert_eq!(entries.len(), subkeys.len());
        assert!(entries.iter().any(|e| !e.display_name.is_empty()));
        assert!(
            dns_rules_in(r"SOFTWARE\VasleshKon missing")
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn decodes_marked_and_plain_text() {
        assert_eq!(decode(b"\xff\xfem\0=\0"), "m=");
        assert_eq!(decode(b"\xef\xbb\xbfmode"), "mode");
        assert_eq!(decode(b"mode"), "mode");
    }
}
