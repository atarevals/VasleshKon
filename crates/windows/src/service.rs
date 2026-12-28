//! Running as a Windows service, and finding the process that does.

use std::ffi::c_void;
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::thread;

use tokio::sync::watch;
use windows_sys::Win32::Foundation::{
    ERROR_CALL_NOT_IMPLEMENTED, ERROR_EXCEPTION_IN_SERVICE, NO_ERROR, WIN32_ERROR,
};
use windows_sys::Win32::System::Services::*;

use crate::observe::proxy_service;

type Body = Box<dyn FnOnce(Running) -> io::Result<()> + Send>;

/// The dispatcher calls back without a context, so the job waits here.
static JOB: Mutex<Option<(Vec<u16>, Body)>> = Mutex::new(None);
static CONTROL: OnceLock<Control> = OnceLock::new();

struct Control {
    handle: AtomicPtr<c_void>,
    ready: AtomicBool,
    stop: watch::Sender<bool>,
}

impl Control {
    fn report(&self, state: SERVICE_STATUS_CURRENT_STATE, error: WIN32_ERROR) {
        let pending = matches!(state, SERVICE_START_PENDING | SERVICE_STOP_PENDING);
        let status = SERVICE_STATUS {
            dwServiceType: SERVICE_WIN32_OWN_PROCESS,
            dwCurrentState: state,
            dwControlsAccepted: match state {
                SERVICE_RUNNING => SERVICE_ACCEPT_STOP | SERVICE_ACCEPT_SHUTDOWN,
                _ => 0,
            },
            dwWin32ExitCode: error,
            dwServiceSpecificExitCode: 0,
            dwCheckPoint: 0,
            dwWaitHint: if pending { 20_000 } else { 0 },
        };
        // SAFETY: the handle came from the registration below and stays valid in this process.
        unsafe { SetServiceStatus(self.handle.load(Ordering::Acquire), &status) };
    }
}

/// Given to the body of a service.
pub struct Running {
    /// Turns true when Windows asks the service to stop.
    pub stop: watch::Receiver<bool>,
}

impl Running {
    /// Call once the service can do its work. Until then Windows shows it as starting.
    pub fn ready(&self) {
        if let Some(control) = CONTROL.get() {
            control.ready.store(true, Ordering::Release);
            control.report(SERVICE_RUNNING, NO_ERROR);
        }
    }
}

/// What Windows is told when the body has ended.
#[derive(Debug, PartialEq, Eq)]
enum End {
    /// The service stays stopped. An error is shown to whoever started it.
    Stopped(WIN32_ERROR),
    /// The process ends without a stopped status, so Windows starts the service again.
    Crash,
}

/// A failed start would only fail again, and a requested stop must stay one. In between, a
/// failure is worth a restart. A panic counts as an error.
fn end_of(result: thread::Result<io::Result<()>>, ready: bool, stopping: bool) -> End {
    match result {
        Ok(Ok(())) => End::Stopped(NO_ERROR),
        _ if ready && !stopping => End::Crash,
        _ => End::Stopped(ERROR_EXCEPTION_IN_SERVICE),
    }
}

/// Runs `body` as the service `name` and returns when it has stopped. If it fails after
/// `Running::ready`, the process ends here and Windows starts it again.
/// Fails when the process was not started by the Service Control Manager.
pub fn run(
    name: &str,
    body: impl FnOnce(Running) -> io::Result<()> + Send + 'static,
) -> io::Result<()> {
    let mut name: Vec<u16> = name.encode_utf16().chain([0]).collect();
    let table = [
        SERVICE_TABLE_ENTRYW {
            lpServiceName: name.as_mut_ptr(),
            lpServiceProc: Some(service_main),
        },
        SERVICE_TABLE_ENTRYW {
            lpServiceName: null_mut(),
            lpServiceProc: None,
        },
    ];
    *JOB.lock().unwrap_or_else(PoisonError::into_inner) = Some((name.clone(), Box::new(body)));
    // SAFETY: the table ends with an empty entry and outlives the call.
    match unsafe { StartServiceCtrlDispatcherW(table.as_ptr()) } {
        0 => Err(io::Error::last_os_error()),
        _ => Ok(()),
    }
}

unsafe extern "system" fn service_main(_: u32, _: *mut *mut u16) {
    let job = JOB.lock().unwrap_or_else(PoisonError::into_inner).take();
    let Some((name, body)) = job else { return };
    let (stop, stopped) = watch::channel(false);
    let control = CONTROL.get_or_init(|| Control {
        handle: AtomicPtr::new(null_mut()),
        ready: AtomicBool::new(false),
        stop,
    });
    // SAFETY: the name is null-terminated and the handler needs no context.
    let handle = unsafe { RegisterServiceCtrlHandlerExW(name.as_ptr(), Some(on_control), null()) };
    if handle.is_null() {
        std::process::exit(1);
    }
    control.handle.store(handle, Ordering::Release);
    control.report(SERVICE_START_PENDING, NO_ERROR);
    let result = catch_unwind(AssertUnwindSafe(|| body(Running { stop: stopped })));
    if let Ok(Err(error)) = &result {
        eprintln!("[!] {error}");
    }
    let stopping = *control.stop.borrow();
    match end_of(result, control.ready.load(Ordering::Acquire), stopping) {
        End::Stopped(error) => control.report(SERVICE_STOPPED, error),
        End::Crash => std::process::exit(1),
    }
}

unsafe extern "system" fn on_control(control: u32, _: u32, _: *mut c_void, _: *mut c_void) -> u32 {
    match (control, CONTROL.get()) {
        (SERVICE_CONTROL_STOP | SERVICE_CONTROL_SHUTDOWN, Some(service)) => {
            service.report(SERVICE_STOP_PENDING, NO_ERROR);
            service.stop.send_replace(true);
            NO_ERROR
        }
        (SERVICE_CONTROL_INTERROGATE, _) => NO_ERROR,
        _ => ERROR_CALL_NOT_IMPLEMENTED,
    }
}

/// The process of a running service, if Windows starts it from `exe`.
pub fn running_pid(name: &str, exe: &Path) -> Option<u32> {
    let service = proxy_service(name).ok()??;
    let quoted = format!("\"{}\"", exe.display()).to_lowercase();
    let ours = service.path.to_lowercase().starts_with(&quoted);
    (ours && service.running && service.pid != 0).then_some(service.pid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_failure_while_running_leads_to_a_restart() {
        let failures: [fn() -> io::Result<()>; 2] = [
            || Err(io::Error::other("broken")),
            || panic!("a planned test panic"),
        ];
        for body in failures {
            let end = |ready, stopping| end_of(catch_unwind(body), ready, stopping);
            let failed = End::Stopped(ERROR_EXCEPTION_IN_SERVICE);
            assert_eq!(end(false, false), failed);
            assert_eq!(end(true, false), End::Crash);
            // Restarting would undo what the user asked for.
            assert_eq!(end(true, true), failed);
        }
        for ready in [false, true] {
            assert_eq!(end_of(Ok(Ok(())), ready, true), End::Stopped(NO_ERROR));
        }
    }
}
