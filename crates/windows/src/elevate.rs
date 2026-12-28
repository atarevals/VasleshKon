//! The window's side of the elevated helper: starting it and talking to it over its private pipe.

use std::ffi::{OsStr, OsString};
use std::io::{self, ErrorKind};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::sync::mpsc::{Receiver, sync_channel};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use vk_wire::v1::{self, host_frame::Kind};
use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
};
use windows_sys::Win32::Foundation::{ERROR_CANCELLED, HWND, WAIT_TIMEOUT};
use windows_sys::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
    GetModuleFileNameW, GetModuleHandleExW,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, GetProcessId, WaitForSingleObject,
};
use windows_sys::Win32::UI::Shell::{
    SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowThreadProcessId, SW_HIDE,
};

use crate::helper::PIPE_PREFIX;
use crate::pipe::{Client, ConnectError};
use crate::setup::{random, user_of};

/// From the approval until the helper serves its pipe. A virus scanner may look at it first.
const START_WAIT: Duration = Duration::from_secs(30);
const START_PAUSE: Duration = Duration::from_millis(50);

/// Whether this is what `launch` returns when the person says no to Windows' prompt.
pub fn is_refused(error: &io::Error) -> bool {
    error.raw_os_error() == Some(ERROR_CANCELLED as i32)
}

/// The helper process. It ends by itself after this process.
pub struct Helper {
    process: OwnedHandle,
    pipe: String,
}

impl Helper {
    /// `launch` gets the arguments, which are plain words, and returns the process it started.
    pub fn start(launch: impl FnOnce(&[&str]) -> io::Result<OwnedHandle>) -> io::Result<Self> {
        let pipe = format!("{PIPE_PREFIX}{:016x}{:016x}", random(), random());
        // SAFETY: the pseudo handle is always valid.
        let user = user_of(unsafe { GetCurrentProcess() })?;
        let window = std::process::id().to_string();
        let process = launch(&["--setup", &pipe, &user, &window])?;
        Ok(Self { process, pipe })
    }

    pub fn is_running(&self) -> bool {
        self.is_running_after(Duration::ZERO)
    }

    /// For a helper that stopped answering. Its pipe closes a moment before the process is gone.
    pub fn is_running_after(&self, wait: Duration) -> bool {
        let wait = wait.as_millis() as u32;
        // SAFETY: the handle is open.
        unsafe { WaitForSingleObject(self.process.as_raw_handle(), wait) == WAIT_TIMEOUT }
    }

    /// Accepts only the pipe that this very process serves. Works again after a lost connection.
    pub fn connect(&self) -> io::Result<Link> {
        // SAFETY: the handle is open.
        let pid = unsafe { GetProcessId(self.process.as_raw_handle()) };
        if pid == 0 {
            return Err(io::Error::last_os_error());
        }
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let hello = vk_wire::hello(env!("CARGO_PKG_VERSION"), "");
        let give_up = Instant::now() + START_WAIT;
        let mut client = loop {
            match runtime.block_on(Client::connect(&self.pipe, pid, &hello)) {
                Err(ConnectError::Absent) if self.is_running() && Instant::now() < give_up => {
                    thread::sleep(START_PAUSE);
                }
                client => break client.map_err(io::Error::other)?,
            }
        };

        let (commands, mut outgoing) = unbounded_channel::<v1::Command>();
        let (sender, frames) = sync_channel(256);
        thread::Builder::new().spawn(move || {
            runtime.block_on(async {
                loop {
                    tokio::select! {
                        command = outgoing.recv() => match command {
                            Some(command) if client.send(&command).await.is_ok() => {}
                            _ => return,
                        },
                        frame = client.next() => {
                            let Ok(Some(frame)) = frame else { return };
                            // Blocks only if nobody reads, and then nothing else is due either.
                            if sender.send(frame).is_err() {
                                return;
                            }
                        }
                    }
                }
            });
        })?;
        Ok(Link {
            commands,
            frames: Mutex::new(frames),
        })
    }
}

/// An open connection to the helper.
pub struct Link {
    commands: UnboundedSender<v1::Command>,
    frames: Mutex<Receiver<Kind>>,
}

impl Link {
    /// `false` if the connection is gone. `true` does not mean that it arrived.
    pub fn send(&self, command: v1::Command) -> bool {
        self.commands.send(command).is_ok()
    }

    /// Waits for the next reply or event. `None` once the connection is gone.
    pub fn next(&self) -> Option<Kind> {
        let frames = self.frames.lock().unwrap_or_else(PoisonError::into_inner);
        frames.recv().ok()
    }
}

/// Starts `program` with administrator rights. Windows asks the person first, and `is_refused`
/// tells whether they declined. `args` have to be plain words.
pub fn launch(program: &Path, args: &[&str]) -> io::Result<OwnedHandle> {
    let wide = |text: &OsStr| text.encode_wide().chain([0]).collect::<Vec<u16>>();
    let folder = wide(program.parent().ok_or(ErrorKind::InvalidInput)?.as_ref());
    let (verb, file) = (wide("runas".as_ref()), wide(program.as_ref()));
    let arguments = wide(args.join(" ").as_ref());
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        // NOASYNC because this thread ends soon and has no message loop.
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        hwnd: own_window(),
        lpVerb: verb.as_ptr(),
        lpFile: file.as_ptr(),
        lpParameters: arguments.as_ptr(),
        lpDirectory: folder.as_ptr(),
        nShow: SW_HIDE,
        ..Default::default()
    };
    // SAFETY: the shell asks for COM on the calling thread. A success is balanced below, all
    // texts are null-terminated and outlive the call, and the structure has its size.
    let started = unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        let started = match ShellExecuteExW(&mut info) {
            0 => Err(io::Error::last_os_error()),
            _ => Ok(info.hProcess),
        };
        if com.is_ok() {
            CoUninitialize();
        }
        started
    }?;
    if started.is_null() {
        return Err(io::Error::other("Windows did not say what it started."));
    }
    // SAFETY: the handle is valid and has no other owner.
    Ok(unsafe { OwnedHandle::from_raw_handle(started) })
}

/// The window in front, if it is ours. Without one the prompt may only blink in the taskbar.
fn own_window() -> HWND {
    // SAFETY: no pointers but one to a local are passed.
    unsafe {
        let window = GetForegroundWindow();
        let mut pid = 0;
        GetWindowThreadProcessId(window, &mut pid);
        match pid == GetCurrentProcessId() {
            true => window,
            false => null_mut(),
        }
    }
}

/// The folder of the program or library this code was built into.
pub fn own_folder() -> io::Result<PathBuf> {
    let mut module = null_mut();
    let mut name = vec![0u16; 32 * 1024];
    let address: fn() -> io::Result<PathBuf> = own_folder;
    // SAFETY: the address lies in this module, which stays loaded while its code runs, and the
    // length is that of the buffer.
    let length = unsafe {
        let flags =
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
        if GetModuleHandleExW(flags, address as *const u16, &mut module) == 0 {
            return Err(io::Error::last_os_error());
        }
        GetModuleFileNameW(module, name.as_mut_ptr(), name.len() as u32) as usize
    };
    if length == 0 || length == name.len() {
        return Err(io::Error::last_os_error());
    }
    let mut path = PathBuf::from(OsString::from_wide(&name[..length]));
    path.pop();
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_library_finds_its_own_folder() {
        let program = std::env::current_exe().unwrap();
        assert_eq!(own_folder().unwrap(), program.parent().unwrap());
    }

    #[test]
    fn only_a_declined_prompt_counts_as_refused() {
        assert!(is_refused(&io::Error::from_raw_os_error(1223)));
        assert!(!is_refused(&io::Error::from_raw_os_error(5)));
        assert!(!is_refused(&io::Error::other("no")));
    }
}
