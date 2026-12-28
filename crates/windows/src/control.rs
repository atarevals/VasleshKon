//! The few things preflight may do to other software. Each needs the rights for its target;
//! without them it fails with `AccessDenied` and changes nothing.

use std::cmp::Ordering;
use std::fmt;
use std::mem::{size_of, zeroed};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr::{null, null_mut};
use std::thread::sleep;
use std::time::{Duration, Instant};

use vk_core::preflight::{Target, Version};
use windows_sys::Wdk::System::SystemServices::RtlGetVersion;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::Services::*;
use windows_sys::Win32::System::SystemInformation::{GetLocalTime, GetSystemTime, OSVERSIONINFOW};
use windows_sys::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
    PROCESS_TERMINATE, TerminateProcess, WaitForSingleObject,
};

const PROCESS_WAIT: Duration = Duration::from_secs(10);
const SERVICE_WAIT: Duration = Duration::from_secs(30);
const SERVICE_PAUSE: Duration = Duration::from_millis(250);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ControlError {
    AccessDenied,
    /// No such service or driver.
    NotFound,
    /// The process id now belongs to another program, which was left alone.
    Reused,
    /// Stopping it would also stop services nobody was asked about. Their display names.
    HasDependents(Vec<String>),
    TimedOut,
    /// A Win32 error code.
    Failed(u32),
}

impl fmt::Display for ControlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AccessDenied => write!(f, "Access is denied. Run as administrator."),
            Self::NotFound => write!(f, "It does not exist."),
            Self::Reused => write!(f, "Its process id now belongs to another program."),
            Self::HasDependents(names) => write!(
                f,
                "Other running services depend on it: {}. Close them first.",
                names.join(", ")
            ),
            Self::TimedOut => write!(f, "It did not stop in time."),
            Self::Failed(code) => {
                let error = std::io::Error::from_raw_os_error(*code as i32);
                write!(f, "{}", crate::reason(&error))
            }
        }
    }
}

impl std::error::Error for ControlError {}

/// The version Windows really is, whatever the program's manifest claims.
pub fn windows_version() -> Version {
    // SAFETY: the structure is plain data that carries its own size.
    let info = unsafe {
        let mut info: OSVERSIONINFOW = zeroed();
        info.dwOSVersionInfoSize = size_of::<OSVERSIONINFOW>() as u32;
        // Documented to succeed always.
        RtlGetVersion(&mut info);
        info
    };
    Version {
        major: info.dwMajorVersion,
        minor: info.dwMinorVersion,
        build: info.dwBuildNumber,
        revision: 0,
    }
}

/// Local time minus UTC, to the quarter hour every time zone uses.
pub fn utc_offset_minutes() -> i32 {
    // SAFETY: both fill a structure of plain data that we own.
    let (local, utc) = unsafe {
        let (mut local, mut utc): (SYSTEMTIME, SYSTEMTIME) = (zeroed(), zeroed());
        GetLocalTime(&mut local);
        GetSystemTime(&mut utc);
        (local, utc)
    };
    let date = |at: &SYSTEMTIME| (at.wYear, at.wMonth, at.wDay);
    let minutes = |at: &SYSTEMTIME| i32::from(at.wHour) * 60 + i32::from(at.wMinute);
    let days = match date(&local).cmp(&date(&utc)) {
        Ordering::Less => -1,
        Ordering::Equal => 0,
        Ordering::Greater => 1,
    };
    let difference = days * 1440 + minutes(&local) - minutes(&utc);
    // The two readings can straddle a minute.
    (difference + 7).div_euclid(15) * 15
}

/// When a process started, to tell it from a later one with the same id. `None` when it is
/// gone or may not be queried.
pub fn process_started(pid: u32) -> Option<u64> {
    let process = open_process(pid, PROCESS_QUERY_LIMITED_INFORMATION).ok()?;
    creation_time(&process).ok()
}

/// Stops exactly the target. Succeeds when it is already stopped.
pub fn stop(target: &Target) -> Result<(), ControlError> {
    match target {
        Target::Process { pid, started } => end_process(*pid, *started),
        Target::Service { name } | Target::Driver { name } => stop_service(name),
    }
}

/// After stopping a conflict: a service no longer starts at all. Other targets have no start type.
pub fn disable(target: &Target) -> Result<(), ControlError> {
    let Target::Service { name } = target else {
        return Ok(());
    };
    set_start_type(
        &open_service(name, SERVICE_CHANGE_CONFIG)?,
        SERVICE_DISABLED,
    )
}

/// After stopping the port's owner: an automatic service becomes manual, any other is left.
pub fn make_manual(target: &Target) -> Result<(), ControlError> {
    let Target::Service { name } = target else {
        return Ok(());
    };
    let service = open_service(name, SERVICE_QUERY_CONFIG | SERVICE_CHANGE_CONFIG)?;
    if start_type(&service)? != SERVICE_AUTO_START {
        return Ok(());
    }
    set_start_type(&service, SERVICE_DEMAND_START)
}

fn last_error() -> ControlError {
    // SAFETY: no preconditions.
    match unsafe { GetLastError() } {
        ERROR_ACCESS_DENIED => ControlError::AccessDenied,
        ERROR_SERVICE_DOES_NOT_EXIST => ControlError::NotFound,
        ERROR_DEPENDENT_SERVICES_RUNNING => ControlError::HasDependents(Vec::new()),
        code => ControlError::Failed(code),
    }
}

pub(crate) fn open_process(pid: u32, access: u32) -> Result<OwnedHandle, ControlError> {
    // SAFETY: a failed open returns null, which is checked before it is owned.
    unsafe {
        let handle = OpenProcess(access, 0, pid);
        if handle.is_null() {
            return Err(last_error());
        }
        Ok(OwnedHandle::from_raw_handle(handle))
    }
}

pub(crate) fn creation_time(process: &OwnedHandle) -> Result<u64, ControlError> {
    // SAFETY: the handle is open and every output is a FILETIME of our own.
    unsafe {
        let mut times: [FILETIME; 4] = zeroed();
        let [created, exited, kernel, user] = &mut times;
        if GetProcessTimes(process.as_raw_handle(), created, exited, kernel, user) == 0 {
            return Err(last_error());
        }
        Ok(u64::from(created.dwHighDateTime) << 32 | u64::from(created.dwLowDateTime))
    }
}

fn exited(process: &OwnedHandle, wait: Duration) -> bool {
    // SAFETY: the handle is open with the right to wait on it.
    unsafe {
        WaitForSingleObject(process.as_raw_handle(), wait.as_millis() as u32) == WAIT_OBJECT_0
    }
}

/// One handle from the check to the kill, so the id cannot move to another process between them.
fn end_process(pid: u32, started: u64) -> Result<(), ControlError> {
    let access = PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE;
    let process = match open_process(pid, access) {
        // No process has this id.
        Err(ControlError::Failed(ERROR_INVALID_PARAMETER)) => return Ok(()),
        opened => opened?,
    };
    if creation_time(&process)? != started {
        return Err(ControlError::Reused);
    }
    if exited(&process, Duration::ZERO) {
        return Ok(());
    }
    // SAFETY: the handle is open with the right to terminate.
    if unsafe { TerminateProcess(process.as_raw_handle(), 1) } == 0 {
        let error = last_error();
        // It may have been ending by itself, which also reports access denied.
        return if exited(&process, PROCESS_WAIT) {
            Ok(())
        } else {
            Err(error)
        };
    }
    if exited(&process, PROCESS_WAIT) {
        Ok(())
    } else {
        Err(ControlError::TimedOut)
    }
}

struct Service(SC_HANDLE);

impl Drop for Service {
    fn drop(&mut self) {
        // SAFETY: this value owns an open handle.
        unsafe { CloseServiceHandle(self.0) };
    }
}

fn open_service(name: &str, access: u32) -> Result<Service, ControlError> {
    let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
    // SAFETY: null names select the local machine, the service name is null-terminated, and
    // each handle is checked before it is owned. A service handle outlives its manager's.
    unsafe {
        let manager = OpenSCManagerW(null(), null(), SC_MANAGER_CONNECT);
        if manager.is_null() {
            return Err(last_error());
        }
        let manager = Service(manager);
        let service = OpenServiceW(manager.0, name.as_ptr(), access);
        if service.is_null() {
            return Err(last_error());
        }
        Ok(Service(service))
    }
}

fn state(service: &Service) -> Result<SERVICE_STATUS_CURRENT_STATE, ControlError> {
    // SAFETY: the structure is plain data and the size passed is its own.
    unsafe {
        let mut status: SERVICE_STATUS_PROCESS = zeroed();
        let size = size_of::<SERVICE_STATUS_PROCESS>() as u32;
        let buffer = (&raw mut status).cast();
        if QueryServiceStatusEx(service.0, SC_STATUS_PROCESS_INFO, buffer, size, &mut 0) == 0 {
            return Err(last_error());
        }
        Ok(status.dwCurrentState)
    }
}

/// Asks a service or driver to stop. Its dependents are never stopped with it.
fn stop_service(name: &str) -> Result<(), ControlError> {
    let access = SERVICE_STOP | SERVICE_QUERY_STATUS | SERVICE_ENUMERATE_DEPENDENTS;
    let service = open_service(name, access)?;
    let ask = || {
        // SAFETY: the handle is open with the right to stop, and `status` receives the answer.
        let asked = unsafe {
            let mut status: SERVICE_STATUS = zeroed();
            ControlService(service.0, SERVICE_CONTROL_STOP, &mut status)
        };
        match (asked == 0).then(last_error) {
            None => Ok(()),
            Some(ControlError::HasDependents(_)) => {
                Err(ControlError::HasDependents(dependents(&service)))
            }
            Some(error) => Err(error),
        }
    };
    stop_with(|| state(&service), ask, SERVICE_WAIT, SERVICE_PAUSE)
}

/// Waits for a service that is starting, asks it to stop, and waits until it has. One that says it
/// cannot listen right now is asked again until the time is up.
fn stop_with(
    mut state: impl FnMut() -> Result<u32, ControlError>,
    mut ask: impl FnMut() -> Result<(), ControlError>,
    wait: Duration,
    pause: Duration,
) -> Result<(), ControlError> {
    let deadline = Instant::now() + wait;
    let mut asked = false;
    let mut trouble = ControlError::TimedOut;
    loop {
        match state()? {
            SERVICE_STOPPED => return Ok(()),
            // On its way, or not listening yet.
            SERVICE_START_PENDING | SERVICE_STOP_PENDING => {}
            _ if asked => {}
            _ => match ask() {
                Ok(()) => {
                    asked = true;
                    trouble = ControlError::TimedOut;
                    continue;
                }
                Err(error @ ControlError::Failed(ERROR_SERVICE_CANNOT_ACCEPT_CTRL)) => {
                    trouble = error;
                }
                // It may have begun to stop by itself.
                Err(error) => match state()? {
                    SERVICE_STOPPED => return Ok(()),
                    SERVICE_STOP_PENDING => {}
                    _ => return Err(error),
                },
            },
        }
        if Instant::now() >= deadline {
            return Err(trouble);
        }
        sleep(pause);
    }
}

/// Display names of the running services that depend on this one.
fn dependents(service: &Service) -> Vec<String> {
    // Room for hundreds of them.
    let mut buffer = vec![0u64; 8 * 1024];
    let size = (buffer.len() * 8) as u32;
    let (mut needed, mut count) = (0, 0);
    // SAFETY: the handle is open with the right to list, and `size` is the buffer's size. On
    // success the buffer starts with `count` entries whose null-terminated names it also holds.
    unsafe {
        let entries = buffer.as_mut_ptr().cast::<ENUM_SERVICE_STATUSW>();
        if EnumDependentServicesW(
            service.0,
            SERVICE_ACTIVE,
            entries,
            size,
            &mut needed,
            &mut count,
        ) == 0
        {
            return Vec::new();
        }
        std::slice::from_raw_parts(entries, count as usize)
            .iter()
            .map(|entry| {
                let text = entry.lpDisplayName;
                let len = (0..).take_while(|&at| *text.add(at) != 0).count();
                String::from_utf16_lossy(std::slice::from_raw_parts(text, len))
            })
            .collect()
    }
}

fn start_type(service: &Service) -> Result<SERVICE_START_TYPE, ControlError> {
    // 8 KiB is the documented maximum.
    let mut buffer = [0u64; 1024];
    let size = size_of_val(&buffer) as u32;
    // SAFETY: the handle is open, `size` is the buffer's size, and success fills the structure.
    unsafe {
        if QueryServiceConfigW(service.0, buffer.as_mut_ptr().cast(), size, &mut 0) == 0 {
            return Err(last_error());
        }
        Ok((*buffer.as_ptr().cast::<QUERY_SERVICE_CONFIGW>()).dwStartType)
    }
}

/// Changes the start type and nothing else.
fn set_start_type(service: &Service, start: SERVICE_START_TYPE) -> Result<(), ControlError> {
    // SAFETY: the handle is open with the right to change. A null or "no change" leaves a field.
    let ok = unsafe {
        ChangeServiceConfigW(
            service.0,
            SERVICE_NO_CHANGE,
            start,
            SERVICE_NO_CHANGE,
            null(),
            null(),
            null_mut(),
            null(),
            null(),
            null(),
            null(),
        )
    };
    if ok == 0 {
        return Err(last_error());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;

    use super::*;

    const REFUSED: ControlError = ControlError::Failed(ERROR_SERVICE_CANNOT_ACCEPT_CTRL);

    /// A service that shows these states, one for each look, and stays in the last. It gives
    /// these answers to a stop, and agrees after that. Returns the result and how often it was
    /// asked.
    fn stop(states: &[u32], answers: &[ControlError]) -> (Result<(), ControlError>, u32) {
        let states = RefCell::new(VecDeque::from(states.to_vec()));
        let mut answers = VecDeque::from(answers.to_vec());
        let asked = Cell::new(0);
        let state = || {
            let mut states = states.borrow_mut();
            Ok(match states.len() {
                1 => states[0],
                _ => states.pop_front().unwrap(),
            })
        };
        let ask = || {
            asked.set(asked.get() + 1);
            answers.pop_front().map_or(Ok(()), Err)
        };
        let wait = Duration::from_millis(60);
        let result = stop_with(state, ask, wait, Duration::from_millis(1));
        (result, asked.get())
    }

    #[test]
    fn a_starting_service_is_asked_once_it_runs() {
        let starting = [
            SERVICE_START_PENDING,
            SERVICE_START_PENDING,
            SERVICE_RUNNING,
            SERVICE_STOP_PENDING,
            SERVICE_STOPPED,
        ];
        let (result, asked) = stop(&starting, &[]);
        assert!(result.is_ok() && asked == 1);
        // Its start failed, so there is nothing to ask.
        let (result, asked) = stop(&[SERVICE_START_PENDING, SERVICE_STOPPED], &[]);
        assert!(result.is_ok() && asked == 0);
    }

    #[test]
    fn a_service_that_cannot_listen_yet_is_asked_again() {
        let running = [SERVICE_RUNNING; 3];
        let states = [&running[..], &[SERVICE_STOPPED]].concat();
        let (result, asked) = stop(&states, &[REFUSED, REFUSED]);
        assert!(result.is_ok() && asked == 3, "{result:?} {asked}");
    }

    #[test]
    fn waiting_ends_with_the_reason() {
        let never = vec![REFUSED; 1000];
        let (result, asked) = stop(&[SERVICE_RUNNING], &never);
        assert!(matches!(result, Err(ControlError::Failed(1061))) && asked > 1);
        let (result, asked) = stop(&[SERVICE_START_PENDING], &[]);
        assert!(matches!(result, Err(ControlError::TimedOut)) && asked == 0);
        // It agreed, but does not go.
        let (result, asked) = stop(&[SERVICE_RUNNING], &[REFUSED]);
        assert!(matches!(result, Err(ControlError::TimedOut)) && asked == 2);
    }

    #[test]
    fn any_other_answer_counts_at_once_unless_it_stops_anyway() {
        let denied = || ControlError::AccessDenied;
        let (result, asked) = stop(&[SERVICE_RUNNING], &[denied()]);
        assert!(matches!(result, Err(ControlError::AccessDenied)) && asked == 1);
        let leaving = [SERVICE_RUNNING, SERVICE_STOP_PENDING, SERVICE_STOPPED];
        let (result, asked) = stop(&leaving, &[denied()]);
        assert!(result.is_ok() && asked == 1);
    }
}
