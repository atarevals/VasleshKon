//! `dns_policy::System` for this computer: the DnsClient WMI classes that the original's
//! cmdlets call. Works from Windows 10 build 17763, so nothing newer is linked.

use std::io;
use std::mem::{size_of_val, zeroed};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, ToSocketAddrs};
use std::ptr::{null, null_mut};

use vk_core::health::{Check, Probe, Status, WMI};
use vk_core::wmi::{STILL_RUNNING, WmiError};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
    CoSetProxyBlanket, CoTaskMemFree, CoUninitialize, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL,
    RPC_C_IMP_LEVEL_IMPERSONATE,
};
use windows::Win32::System::Ole::{SafeArrayGetElement, SafeArrayGetLBound, SafeArrayGetUBound};
use windows::Win32::System::Variant::{
    InitVariantFromStringArray, VARIANT, VariantGetElementCount, VariantGetStringElem,
    VariantToStringAlloc,
};
use windows::Win32::System::Wmi::{
    IEnumWbemClassObject, IWbemCallResult, IWbemClassObject, IWbemContext, IWbemLocator, IWbemServices,
    WBEM_FLAG_CONNECT_USE_MAX_WAIT, WBEM_FLAG_CREATE_OR_UPDATE, WBEM_FLAG_FORWARD_ONLY,
    WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_FLAG_UPDATE_ONLY, WBEM_GENERIC_FLAG_TYPE, WbemContext,
    WbemLocator,
};
use windows::core::{BSTR, HSTRING, IUnknown, Interface, PCWSTR};
use windows_sys::Win32::Foundation::{ERROR_BUFFER_OVERFLOW, ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_MULTICAST, GetAdaptersAddresses, GetIfEntry2,
    IP_ADAPTER_ADDRESSES_LH, MIB_IF_ROW2,
};
use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows_sys::Win32::Networking::WinSock::{
    AF_INET, AF_INET6, AF_UNSPEC, IpPrefixOriginWellKnown, SOCKADDR, SOCKADDR_IN, SOCKADDR_IN6,
};
use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};

use crate::dns_policy::{Adapter, Rule, System, is_own_comment};
use crate::observe::dns_rules;

const NRPT_NAMESPACE: &str = r"ROOT\Microsoft\Windows\DNS";
const CIM_NAMESPACE: &str = r"ROOT\StandardCimv2";
const NRPT: &str = "PS_DnsClientNrptRule";
const DOH: &str = "MSFT_DNSClientDohServerAddress";
const CACHE: &str = "MSFT_DNSClientCache";
const SERVERS: &str = "MSFT_DNSClientServerAddress";
/// The longest any one WMI call is waited for, in milliseconds.
const WAIT: i32 = 30_000;
const LIST: &str = "read or make a list";
/// Values of `vt` in a VARIANT.
const VT_ARRAY: u16 = 0x2000;
const VT_UNKNOWN: u16 = 13;
/// RPC_C_AUTHN_WINNT and RPC_C_AUTHZ_NONE.
const NTLM: u32 = 10;
const NO_AUTHORIZATION: u32 = 0;

/// The real system. Every call opens and closes what it needs.
pub struct Windows;

/// COM for this thread while it lives.
struct Com {
    initialized: bool,
}

impl Com {
    fn new() -> Self {
        // SAFETY: no reserved argument. A thread that already uses another model keeps it.
        let result = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        Self {
            initialized: result.is_ok(),
        }
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.initialized {
            // SAFETY: balances the successful call in `new`.
            unsafe { CoUninitialize() };
        }
    }
}

/// A WMI connection. The fields drop in order, so COM outlives the interface.
struct Wmi {
    services: IWbemServices,
    _com: Com,
}

/// Turns the error of a call into one that says what was tried.
fn failed(operation: &'static str) -> impl Fn(windows::core::Error) -> io::Error {
    move |error| wmi_error(error.code().0 as u32, operation)
}

fn wmi_error(code: u32, operation: &'static str) -> io::Error {
    io::Error::other(WmiError {
        code,
        operation,
        ..WmiError::default()
    })
}

/// Adds where it happened.
fn at(namespace: &str, class: &str, member: &str) -> impl Fn(io::Error) -> io::Error {
    move |error| match error.downcast::<WmiError>() {
        Ok(error) => io::Error::other(error.at(namespace, class, member)),
        Err(error) => error,
    }
}

/// The WMI failure inside an error, if it is one.
pub fn wmi_cause(error: &io::Error) -> Option<&WmiError> {
    error.get_ref()?.downcast_ref()
}

/// Waits for a call that returned at once, then reports how it ended.
fn finish(call: Option<IWbemCallResult>) -> io::Result<IWbemCallResult> {
    let call = call.ok_or_else(|| io::Error::other("WMI: no call result"))?;
    let mut status = 0;
    // The wrapper hides the difference between done and still running, so call the method itself.
    // SAFETY: the interface is alive and the out pointer is valid.
    let waited = unsafe {
        (Interface::vtable(&call).GetCallStatus)(Interface::as_raw(&call), WAIT, &mut status)
    };
    if waited.0 as u32 == STILL_RUNNING {
        return Err(wmi_error(STILL_RUNNING, "wait for the call"));
    }
    waited.ok().map_err(failed("wait for the call"))?;
    let status = windows::core::HRESULT(status);
    status.ok().map_err(failed("run the call"))?;
    Ok(call)
}

fn later() -> WBEM_GENERIC_FLAG_TYPE {
    WBEM_GENERIC_FLAG_TYPE(WBEM_FLAG_RETURN_IMMEDIATELY.0)
}

impl Wmi {
    fn connect(namespace: &str) -> io::Result<Self> {
        let com = Com::new();
        // SAFETY: COM is initialized for this thread, and every argument outlives its call.
        let services = unsafe {
            let locator: IWbemLocator =
                CoCreateInstance(&WbemLocator, None::<&IUnknown>, CLSCTX_INPROC_SERVER)
                    .map_err(failed("start WMI"))?;
            let empty = BSTR::new();
            let services = locator
                .ConnectServer(
                    &BSTR::from(namespace),
                    &empty,
                    &empty,
                    &empty,
                    WBEM_FLAG_CONNECT_USE_MAX_WAIT.0,
                    &empty,
                    None,
                )
                .map_err(failed("open the namespace"))?;
            CoSetProxyBlanket(
                &services,
                NTLM,
                NO_AUTHORIZATION,
                PCWSTR::null(),
                RPC_C_AUTHN_LEVEL_CALL,
                RPC_C_IMP_LEVEL_IMPERSONATE,
                None,
                EOAC_NONE,
            )
            .map_err(failed("open the namespace"))?;
            services
        };
        Ok(Self {
            services,
            _com: com,
        })
    }

    fn class(&self, name: &str) -> io::Result<IWbemClassObject> {
        let mut call = None;
        // SAFETY: the out pointer is valid.
        unsafe {
            self.services
                .GetObject(&BSTR::from(name), later(), None, None, Some(&mut call))
        }
        .map_err(failed("read the class"))?;
        // SAFETY: the call has finished.
        unsafe { finish(call)?.GetResultObject(WAIT) }.map_err(failed("read the class"))
    }

    /// Calls a static method and returns its out parameters. A return value other than zero is
    /// an error.
    fn call(
        &self,
        class: &str,
        method: &str,
        arguments: &[(&str, VARIANT)],
    ) -> io::Result<Option<IWbemClassObject>> {
        let definition = self.class(class)?;
        let (mut input, mut output) = (None, None);
        // SAFETY: the names are null-terminated and the out pointers are valid.
        unsafe {
            definition
                .GetMethod(&HSTRING::from(method), 0, &mut input, &mut output)
                .map_err(failed("find the method"))?;
        }
        let parameters = match input {
            Some(input) => {
                // SAFETY: `input` describes the parameters of this method.
                Some(unsafe { input.SpawnInstance(0) }.map_err(failed("fill in the method"))?)
            }
            None => None,
        };
        for (name, value) in arguments {
            let parameters = parameters
                .as_ref()
                .ok_or_else(|| io::Error::other("WMI: no parameters"))?;
            put(parameters, name, value)?;
        }
        let mut call = None;
        // SAFETY: every pointer is valid for the call.
        unsafe {
            self.services.ExecMethod(
                &BSTR::from(class),
                &BSTR::from(method),
                later(),
                None,
                parameters.as_ref(),
                None,
                Some(&mut call),
            )
        }
        .map_err(failed("run the method"))?;
        // SAFETY: the call has finished.
        let result = unsafe { finish(call)?.GetResultObject(WAIT) }.ok();
        if let Some(result) = &result
            && let Ok(code) = i32::try_from(&get(result, "ReturnValue")?)
            && code != 0
        {
            return Err(wmi_error(code as u32, "run the method"));
        }
        Ok(result)
    }
}

/// The installed virus scanners, except the one that belongs to Windows. Empty if they cannot be
/// read, as on a server, which has no such list.
pub fn security_software() -> Vec<String> {
    let mut names = virus_scanners().unwrap_or_default();
    names.sort();
    names.dedup();
    names.retain(|name| name != "Windows Defender");
    names
}

fn virus_scanners() -> io::Result<Vec<String>> {
    let wmi = Wmi::connect(r"ROOT\SecurityCenter2")?;
    let found = wmi.query("SELECT displayName FROM AntiVirusProduct")?;
    let mut names = Vec::new();
    while let Some(object) = next(&found)? {
        names.push(text(&object, "displayName")?);
    }
    Ok(names)
}

/// `None` after the last object.
fn next(found: &IEnumWbemClassObject) -> io::Result<Option<IWbemClassObject>> {
    let mut objects = [None];
    // SAFETY: the array and the count are valid for the call.
    let result = unsafe { found.Next(WAIT, &mut objects, &mut 0) };
    if result.0 as u32 == STILL_RUNNING {
        return Err(wmi_error(STILL_RUNNING, "read the query"));
    }
    result.ok().map_err(failed("read the query"))?;
    let [object] = objects;
    Ok(object)
}

impl Wmi {
    fn query(&self, query: &str) -> io::Result<IEnumWbemClassObject> {
        let flags = WBEM_GENERIC_FLAG_TYPE(WBEM_FLAG_FORWARD_ONLY.0 | later().0);
        // SAFETY: both strings live through the call.
        unsafe {
            self.services
                .ExecQuery(&BSTR::from("WQL"), &BSTR::from(query), flags, None)
        }
        .map_err(failed("send the query"))
    }
}

fn put(object: &IWbemClassObject, name: &str, value: &VARIANT) -> io::Result<()> {
    // SAFETY: the name is null-terminated and the value lives through the call.
    unsafe { object.Put(&HSTRING::from(name), 0, value, 0) }
        .map_err(failed("set a property"))
        .map_err(at("", "", name))
}

fn get(object: &IWbemClassObject, name: &str) -> io::Result<VARIANT> {
    let mut value = VARIANT::default();
    // SAFETY: the name is null-terminated and the out pointer is valid.
    unsafe { object.Get(&HSTRING::from(name), 0, &mut value, None, None) }
        .map_err(failed("read a property"))
        .map_err(at("", "", name))?;
    Ok(value)
}

fn kind(value: &VARIANT) -> u16 {
    // SAFETY: every VARIANT starts with its type.
    unsafe { value.Anonymous.Anonymous.vt.0 }
}

fn text(object: &IWbemClassObject, name: &str) -> io::Result<String> {
    let value = get(object, name)?;
    // SAFETY: the value is valid, and the returned string is freed after it is copied.
    unsafe {
        let Ok(text) = VariantToStringAlloc(&value) else {
            return Ok(String::new());
        };
        let copy = text.to_string().map_err(io::Error::other);
        CoTaskMemFree(Some(text.0.cast()));
        copy
    }
}

fn texts(object: &IWbemClassObject, name: &str) -> io::Result<Vec<String>> {
    let value = get(object, name)?;
    if kind(&value) & VT_ARRAY == 0 {
        return Ok(Vec::new());
    }
    // SAFETY: the value is an array, and each string is freed after it is copied.
    unsafe {
        (0..VariantGetElementCount(&value))
            .map(|index| {
                let element = VariantGetStringElem(&value, index).map_err(failed(LIST))?;
                let text = element.to_string().map_err(io::Error::other);
                CoTaskMemFree(Some(element.0.cast()));
                text
            })
            .collect()
    }
}

/// The objects in an array property.
fn objects(object: &IWbemClassObject, name: &str) -> io::Result<Vec<IWbemClassObject>> {
    let value = get(object, name)?;
    if kind(&value) != VT_ARRAY | VT_UNKNOWN {
        return Ok(Vec::new());
    }
    // SAFETY: the value holds a one-dimensional array of interfaces, and each element comes
    // with its own reference.
    unsafe {
        let array = value.Anonymous.Anonymous.Anonymous.parray;
        let first = SafeArrayGetLBound(array, 1).map_err(failed(LIST))?;
        let last = SafeArrayGetUBound(array, 1).map_err(failed(LIST))?;
        (first..=last)
            .map(|index| {
                let mut element: Option<IUnknown> = None;
                SafeArrayGetElement(array, &index, (&raw mut element).cast())
                    .map_err(failed(LIST))?;
                let element = element.ok_or_else(|| io::Error::other("WMI: empty element"))?;
                element.cast::<IWbemClassObject>().map_err(failed(LIST))
            })
            .collect()
    }
}

fn string_array(values: &[String]) -> io::Result<VARIANT> {
    let wide: Vec<HSTRING> = values.iter().map(HSTRING::from).collect();
    let pointers: Vec<PCWSTR> = wide.iter().map(|value| PCWSTR(value.as_ptr())).collect();
    // SAFETY: each pointer is a null-terminated string that lives through the call, which
    // copies them.
    unsafe { InitVariantFromStringArray(&pointers) }.map_err(failed(LIST))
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
    // SAFETY: the caller's string ends in a null.
    let length = (0..).take_while(|&i| unsafe { *text.add(i) } != 0).count();
    // SAFETY: these units were just read.
    String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(text, length) })
}

fn check(status: u32) -> io::Result<()> {
    if status != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(status as i32));
    }
    Ok(())
}

/// Whether the servers of one family were set by hand. Windows keeps those apart from the ones
/// the network gives.
fn configured(id: &str, v6: bool) -> io::Result<bool> {
    let family = if v6 { "Tcpip6" } else { "Tcpip" };
    let key = wide(&format!(
        r"SYSTEM\CurrentControlSet\Services\{family}\Parameters\Interfaces\{id}"
    ));
    let value = wide("NameServer");
    let mut buffer = [0u16; 512];
    let mut bytes = size_of_val(&buffer) as u32;
    // SAFETY: the buffer holds `bytes` bytes, and the names are null-terminated.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if status == ERROR_FILE_NOT_FOUND {
        return Ok(false);
    }
    check(status)?;
    // SAFETY: the call ends the string with a null.
    let servers = unsafe { from_wide(buffer.as_ptr()) };
    Ok(!servers.trim().is_empty())
}

/// # Safety
/// `address` points to a socket address with the layout its family names.
unsafe fn ip(address: *const SOCKADDR) -> Option<IpAddr> {
    // SAFETY: the caller guarantees the layout.
    unsafe {
        match (*address).sa_family {
            AF_INET => {
                let address = (*address.cast::<SOCKADDR_IN>()).sin_addr.S_un.S_addr;
                Some(Ipv4Addr::from(address.to_ne_bytes()).into())
            }
            AF_INET6 => {
                let address = (*address.cast::<SOCKADDR_IN6>()).sin6_addr.u.Byte;
                Some(Ipv6Addr::from(address).into())
            }
            _ => None,
        }
    }
}

/// The adapter list of Windows, in a buffer aligned for it.
fn adapter_buffer() -> io::Result<Vec<u64>> {
    let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST;
    let mut bytes = 16 * 1024;
    loop {
        let mut buffer = vec![0u64; (bytes as usize).div_ceil(8)];
        // SAFETY: the buffer holds `bytes` bytes.
        let status = unsafe {
            GetAdaptersAddresses(
                AF_UNSPEC.into(),
                flags,
                null(),
                buffer.as_mut_ptr().cast(),
                &mut bytes,
            )
        };
        match status {
            ERROR_BUFFER_OVERFLOW => {}
            status => return check(status).map(|()| buffer),
        }
    }
}

impl System for Windows {
    fn rules(&self) -> io::Result<Vec<Rule>> {
        let read = || -> io::Result<Vec<Rule>> {
            let wmi = Wmi::connect(NRPT_NAMESPACE)?;
            let Some(result) = wmi.call(NRPT, "Get", &[])? else {
                return Ok(Vec::new());
            };
            objects(&result, "cmdletOutput")?
                .iter()
                .map(|rule| {
                    Ok(Rule {
                        name: text(rule, "Name")?,
                        comment: text(rule, "Comment")?,
                        display_name: text(rule, "DisplayName")?,
                        namespaces: texts(rule, "Namespace")?,
                        servers: texts(rule, "NameServers")?,
                    })
                })
                .collect()
        };
        read().map_err(at(NRPT_NAMESPACE, NRPT, "Get"))
    }

    fn has_stored_rule(&self) -> io::Result<bool> {
        let rules = dns_rules()
            .map_err(|_| io::Error::other("The DNS rules in the registry could not be read"))?;
        Ok(rules.iter().any(|rule| is_own_comment(&rule.comment)))
    }

    fn add_rule(&self, rule: &Rule) -> io::Result<()> {
        let place = at(NRPT_NAMESPACE, NRPT, "Add");
        let wmi = Wmi::connect(NRPT_NAMESPACE).map_err(&place)?;
        let arguments = [
            ("Comment", VARIANT::from(rule.comment.as_str())),
            ("DisplayName", VARIANT::from(rule.display_name.as_str())),
            ("Namespace", string_array(&rule.namespaces)?),
            ("NameServers", string_array(&rule.servers)?),
        ];
        wmi.call(NRPT, "Add", &arguments)
            .map(drop)
            .map_err(place)
    }

    fn remove_rule(&self, name: &str) -> io::Result<()> {
        let place = at(NRPT_NAMESPACE, NRPT, "Remove");
        let wmi = Wmi::connect(NRPT_NAMESPACE).map_err(&place)?;
        let arguments = [
            ("Name", VARIANT::from(name)),
            ("Force", VARIANT::from(true)),
        ];
        wmi.call(NRPT, "Remove", &arguments)
            .map(drop)
            .map_err(place)
    }

    fn adapters(&self) -> io::Result<Vec<Adapter>> {
        let buffer = adapter_buffer()?;
        let mut adapters = Vec::new();
        // SAFETY: the call succeeded, so the linked lists and strings stay inside the buffer.
        unsafe {
            let mut next = buffer.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
            while let Some(adapter) = next.as_ref() {
                next = adapter.Next;
                let id_length = (0..)
                    .take_while(|&i| *adapter.AdapterName.add(i) != 0)
                    .count();
                let id = std::slice::from_raw_parts(adapter.AdapterName, id_length);
                let id = String::from_utf8_lossy(id).into_owned();

                let (mut v4, mut v6) = (Vec::new(), Vec::new());
                let mut server = adapter.FirstDnsServerAddress;
                while let Some(entry) = server.as_ref() {
                    server = entry.Next;
                    match ip(entry.Address.lpSockaddr) {
                        Some(IpAddr::V4(address)) => v4.push(address),
                        Some(IpAddr::V6(address)) => v6.push(address),
                        None => {}
                    }
                }
                let mut global_v6 = false;
                let mut own = adapter.FirstUnicastAddress;
                while let Some(entry) = own.as_ref() {
                    own = entry.Next;
                    if let Some(IpAddr::V6(address)) = ip(entry.Address.lpSockaddr) {
                        global_v6 |= entry.PrefixOrigin != IpPrefixOriginWellKnown
                            && !address.is_unicast_link_local();
                    }
                }
                let mut row: MIB_IF_ROW2 = zeroed();
                row.InterfaceLuid = adapter.Luid;
                check(GetIfEntry2(&mut row))?;
                adapters.push(Adapter {
                    index: adapter.Anonymous1.Anonymous.IfIndex,
                    name: from_wide(adapter.FriendlyName),
                    description: from_wide(adapter.Description),
                    up: adapter.OperStatus == IfOperStatusUp,
                    // The first flag is HardwareInterface.
                    hardware: row.InterfaceAndOperStatusFlags._bitfield & 1 != 0,
                    static_v4: configured(&id, false)?,
                    static_v6: configured(&id, true)?,
                    id,
                    v4,
                    v6,
                    global_v6,
                });
            }
        }
        Ok(adapters)
    }

    fn set_servers(&self, adapter: &str, v6: bool, servers: &[IpAddr]) -> io::Result<()> {
        let index = self
            .adapters()?
            .into_iter()
            .find(|a| a.id == adapter)
            .map(|a| a.index)
            .ok_or(io::ErrorKind::NotFound)?;
        let place = &at(CIM_NAMESPACE, SERVERS, "");
        let wmi = Wmi::connect(CIM_NAMESPACE).map_err(place)?;
        // AF_INET or AF_INET6.
        let family = if v6 { 23 } else { 2 };
        let query = format!(
            "SELECT * FROM {SERVERS} WHERE InterfaceIndex={index} AND AddressFamily={family}"
        );
        let found = wmi.query(&query).and_then(|found| next(&found));
        let instance = found
            .map_err(place)?
            .ok_or_else(|| io::Error::other("Windows lists no DNS settings for this adapter"))?;
        // Set-DnsClientServerAddress passes these as options of the change.
        // SAFETY: COM is initialized while `wmi` lives.
        let options: IWbemContext =
            unsafe { CoCreateInstance(&WbemContext, None::<&IUnknown>, CLSCTX_INPROC_SERVER) }
                .map_err(failed("start WMI"))?;
        let (name, value) = if servers.is_empty() {
            ("ResetServerAddresses", VARIANT::from(true))
        } else {
            let list: Vec<_> = servers.iter().map(IpAddr::to_string).collect();
            ("ServerAddresses", string_array(&list)?)
        };
        let mut call = None;
        // SAFETY: the name is null-terminated and everything lives through the calls.
        unsafe {
            options
                .SetValue(&HSTRING::from(name), 0, &value)
                .map_err(failed("set an option"))
                .map_err(place)?;
            let flags = WBEM_GENERIC_FLAG_TYPE(WBEM_FLAG_UPDATE_ONLY.0 | later().0);
            wmi.services
                .PutInstance(&instance, flags, &options, Some(&mut call))
                .map_err(failed("save the settings"))
                .map_err(place)?;
        }
        finish(call).map_err(place)?;
        // A change that reports success and does nothing is still a failure.
        if configured(adapter, v6)? == servers.is_empty() {
            return Err(io::Error::other("Windows did not apply the DNS change"));
        }
        Ok(())
    }

    fn register_doh(&self, server: IpAddr, template: &str) -> io::Result<()> {
        let place = &at(CIM_NAMESPACE, DOH, "");
        let wmi = Wmi::connect(CIM_NAMESPACE).map_err(place)?;
        let class = wmi.class(DOH).map_err(place)?;
        // SAFETY: the class was read from this connection.
        let entry = unsafe { class.SpawnInstance(0) }.map_err(failed("make an entry"))?;
        put(
            &entry,
            "ServerAddress",
            &VARIANT::from(server.to_string().as_str()),
        )?;
        put(&entry, "DohTemplate", &VARIANT::from(template))?;
        put(&entry, "AllowFallbackToUdp", &VARIANT::from(true))?;
        put(&entry, "AutoUpgrade", &VARIANT::from(true))?;
        let flags = WBEM_GENERIC_FLAG_TYPE(WBEM_FLAG_CREATE_OR_UPDATE.0 | later().0);
        let mut call = None;
        // SAFETY: the instance lives through the call.
        unsafe {
            wmi.services
                .PutInstance(&entry, flags, None, Some(&mut call))
        }
        .map_err(failed("save the entry"))
        .map_err(place)?;
        finish(call).map(drop).map_err(place)
    }

    fn flush(&self) -> io::Result<()> {
        let clear = || Wmi::connect(CIM_NAMESPACE)?.call(CACHE, "Clear", &[]);
        clear().map(drop).map_err(at(CIM_NAMESPACE, CACHE, "Clear"))
    }

    fn resolve(&self, name: &str) -> Vec<IpAddr> {
        let found = (name, 0).to_socket_addrs().into_iter().flatten();
        found.map(|address| address.ip()).collect()
    }
}

/// Whether a class with these methods is there. Runs nothing.
fn offers(namespace: &str, class: &str, methods: &[&str]) -> io::Result<()> {
    let wmi = Wmi::connect(namespace).map_err(at(namespace, "", ""))?;
    let definition = wmi.class(class).map_err(at(namespace, class, ""))?;
    for method in methods {
        let (mut input, mut output) = (None, None);
        // SAFETY: the name is null-terminated and the out pointers are valid.
        unsafe { definition.GetMethod(&HSTRING::from(*method), 0, &mut input, &mut output) }
            .map_err(failed("find the method"))
            .map_err(at(namespace, class, method))?;
    }
    Ok(())
}

/// Setup works without any of these, so something that is missing is not a failure. Something that
/// is there and does not work is.
fn judge(name: &'static str, result: io::Result<()>, advice: &'static str) -> Check {
    let Err(error) = result else {
        return Check::new(WMI, name, Status::Pass);
    };
    let cause = wmi_cause(&error).cloned();
    let status = match &cause {
        Some(cause) if cause.is_missing() => Status::Unsupported,
        _ => Status::Fail,
    };
    Check {
        error: cause,
        ..Check::new(WMI, name, status)
            .note(error.to_string())
            .advice(advice)
    }
}

/// What the system check asks WMI. All of it only reads.
pub fn probes() -> Vec<Probe> {
    const NO_RULES: &str = "Windows cannot manage DNS rules through WMI on this PC. VasleshKon \
                            works with hosts entries instead.";
    const NO_SERVERS: &str = "Cloudflare system DNS cannot be set from VasleshKon on this PC. \
                              Everything else works without it.";
    const NO_DOH: &str = "This Windows has no DNS over HTTPS list. It came with Windows 11.";
    let probe = |name, advice, ask: fn() -> io::Result<()>| Probe {
        group: WMI,
        name,
        run: Box::new(move || judge(name, ask(), advice)),
    };
    vec![
        probe("DNS rule provider", NO_RULES, || {
            offers(NRPT_NAMESPACE, NRPT, &["Get", "Add", "Remove"])
        }),
        probe("DNS rules can be read", NO_RULES, || {
            Windows.rules().map(drop)
        }),
        probe("DNS server settings", NO_SERVERS, || {
            offers(CIM_NAMESPACE, SERVERS, &[])
        }),
        probe("DNS cache", NO_SERVERS, || {
            offers(CIM_NAMESPACE, CACHE, &["Clear"])
        }),
        probe("DNS over HTTPS list", NO_DOH, || {
            offers(CIM_NAMESPACE, DOH, &[])
        }),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The names and numbers in `vk_core::wmi` are those of Windows.
    #[test]
    fn known_codes_are_the_ones_of_windows() {
        use windows::Win32::System::Wmi::*;
        for (code, symbol) in [
            (WBEM_E_FAILED, "WBEM_E_FAILED"),
            (WBEM_E_NOT_FOUND, "WBEM_E_NOT_FOUND"),
            (WBEM_E_ACCESS_DENIED, "WBEM_E_ACCESS_DENIED"),
            (WBEM_E_PROVIDER_FAILURE, "WBEM_E_PROVIDER_FAILURE"),
            (WBEM_E_NOT_AVAILABLE, "WBEM_E_NOT_AVAILABLE"),
            (WBEM_E_NOT_SUPPORTED, "WBEM_E_NOT_SUPPORTED"),
            (WBEM_E_INVALID_NAMESPACE, "WBEM_E_INVALID_NAMESPACE"),
            (WBEM_E_INVALID_CLASS, "WBEM_E_INVALID_CLASS"),
            (WBEM_E_PROVIDER_NOT_FOUND, "WBEM_E_PROVIDER_NOT_FOUND"),
            (WBEM_E_PROVIDER_LOAD_FAILURE, "WBEM_E_PROVIDER_LOAD_FAILURE"),
            (WBEM_E_TRANSPORT_FAILURE, "WBEM_E_TRANSPORT_FAILURE"),
            (WBEM_E_INVALID_METHOD, "WBEM_E_INVALID_METHOD"),
            (WBEM_E_SHUTTING_DOWN, "WBEM_E_SHUTTING_DOWN"),
            (WBEM_E_TIMED_OUT, "WBEM_E_TIMED_OUT"),
            (WBEM_S_TIMEDOUT, "WBEM_S_TIMEDOUT"),
        ] {
            let error = wmi_error(code.0 as u32, "");
            assert_eq!(wmi_cause(&error).unwrap().symbol(), symbol);
        }
    }

    /// Reads only. This is how a missing namespace, class and method look on a real Windows. The
    /// middle one is the 0x80041002 of the reports.
    #[test]
    fn what_is_missing_is_named() {
        let missing = r"ROOT\VasleshKonMissing";
        let of = |namespace, class, methods: &[&str]| {
            let error = offers(namespace, class, methods).unwrap_err();
            wmi_cause(&error).unwrap().clone()
        };
        let namespace = of(missing, NRPT, &[]);
        assert_eq!(namespace.symbol(), "WBEM_E_INVALID_NAMESPACE");
        assert_eq!(namespace.namespace, missing);
        let class = of(NRPT_NAMESPACE, "PS_VasleshKonMissing", &[]);
        assert_eq!(class.symbol(), "WBEM_E_NOT_FOUND");
        assert_eq!(class.class, "PS_VasleshKonMissing");
        let method = of(NRPT_NAMESPACE, NRPT, &["VasleshKonMissing"]);
        assert_eq!(method.symbol(), "WBEM_E_NOT_FOUND");
        assert_eq!(method.member, "VasleshKonMissing");
        assert!([namespace, class, method].iter().all(WmiError::is_missing));
    }

    #[test]
    fn the_stored_rules_can_be_read() {
        Windows.has_stored_rule().unwrap();
    }

    /// Reads only. Every adapter this computer has must come back whole.
    #[test]
    fn adapters_can_be_read() {
        let adapters = Windows.adapters().unwrap();
        assert!(
            adapters
                .iter()
                .all(|a| !a.id.is_empty() && !a.name.is_empty())
        );
    }

    /// Reads only, and works without elevation.
    #[test]
    fn virus_scanners_can_be_read() {
        println!("{:?}", virus_scanners().unwrap());
        let named = security_software();
        assert!(!named.iter().any(|name| name == "Windows Defender"));
    }

    #[test]
    fn rules_can_be_read() {
        Windows.rules().unwrap();
    }
}
