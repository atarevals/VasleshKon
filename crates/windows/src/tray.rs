//! The optional notification icon of the signed-in user, one per session. It only reads the
//! service and opens the app. What it says and when it repairs is `vk_core::tray`.

use std::cell::Cell;
use std::ffi::c_void;
use std::io;
use std::mem::{size_of, zeroed};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::process::Command as Program;
use std::ptr::{null, null_mut};
use std::time::Duration;

use vk_core::config::ServiceConfig;
use vk_core::status::UPDATE_BRIDGE_PORT;
use vk_core::tray::{Command, ServiceState, TOOLTIP, menu, repairs};
use windows_sys::Win32::Foundation::{
    ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, POINT, WPARAM,
};
use windows_sys::Win32::Graphics::Gdi::{
    BITMAP, DeleteObject, GetBitmapBits, GetObjectW, SetBitmapBits,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::Shell::{
    ExtractIconExW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::{observe, profiles};

/// Names the hidden window, so a test can find it.
pub const WINDOW_CLASS: &str = "VasleshKonTray";
/// Where setup puts the app, below the service's folder.
const APP: &str = r"App\vasleshkon.exe";
const MUTEX: &str = r"Local\VasleshKon.Tray";
const SERVICE: &str = "VasleshKonProxy";
/// The message the icon sends for mouse events.
const FROM_ICON: u32 = WM_APP + 1;
const ICON_ID: u32 = 1;
const EVERY_MILLIS: u32 = 10_000;

struct Tray {
    /// The install folder, holding `service.conf` and the app.
    folder: PathBuf,
    app: PathBuf,
    icon: HICON,
    offline: HICON,
    /// Sent to every window when Explorer starts again, and the icon is gone.
    taskbar_created: u32,
    state: Cell<ServiceState>,
}

fn wide(text: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}

/// The sign-in task and the app share a single notification icon.
pub fn run(folder: &Path, app_folder: bool) -> io::Result<()> {
    if profiles::elevated_by_uac()? {
        return Err(io::Error::other(
            "The tray runs without administrator rights.",
        ));
    }
    let app = folder.join(if app_folder { "vasleshkon.exe" } else { APP });
    let config_dir = if app_folder {
        observe::WindowsObserver::from_env()
            .map_err(io::Error::other)?
            .install_dir
    } else {
        folder.to_owned()
    };
    // Held until the process ends.
    let _mutex = match single_instance()? {
        Some(mutex) => mutex,
        None => return Ok(()),
    };
    // SAFETY: every string is null-terminated and outlives the call that reads it, every
    // structure is zeroed and carries its own size, and `tray` outlives the window: the loop
    // ends only after the window is destroyed.
    unsafe {
        SetProcessDPIAware();
        let instance = GetModuleHandleW(null());
        let class = wide(WINDOW_CLASS);
        let mut registration: WNDCLASSW = zeroed();
        registration.lpfnWndProc = Some(handle);
        registration.hInstance = instance;
        registration.lpszClassName = class.as_ptr();
        if RegisterClassW(&registration) == 0 {
            return Err(io::Error::last_os_error());
        }
        let icon = load_icon(&app);
        let tray = Tray {
            folder: config_dir,
            app,
            icon,
            offline: red_icon(icon).unwrap_or(icon),
            taskbar_created: RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()),
            state: Cell::new(ServiceState::Unavailable),
        };
        // A top-level window that is never shown: a message-only one would miss broadcasts.
        let window = CreateWindowExW(
            0,
            class.as_ptr(),
            class.as_ptr(),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if window.is_null() {
            return Err(io::Error::last_os_error());
        }
        SetWindowLongPtrW(window, GWLP_USERDATA, &raw const tray as isize);
        add_icon(window, &tray);
        update_state(window, &tray);
        repair(&tray);
        if SetTimer(window, 2, 1500, None) == 0 {
            return Err(io::Error::last_os_error());
        }
        if SetTimer(window, 1, EVERY_MILLIS, None) == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut message: MSG = zeroed();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    Ok(())
}

/// `None` when another tray of this session holds the name.
fn single_instance() -> io::Result<Option<OwnedHandle>> {
    let name = wide(MUTEX);
    // SAFETY: the name is null-terminated, and the handle is checked before it is owned.
    unsafe {
        let handle = CreateMutexW(null(), 0, name.as_ptr());
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        let existed = GetLastError() == ERROR_ALREADY_EXISTS;
        let handle = OwnedHandle::from_raw_handle(handle);
        Ok((!existed).then_some(handle))
    }
}

/// The app's own small icon, or the system's program icon.
fn load_icon(path: &Path) -> HICON {
    let app = wide(path);
    // SAFETY: the path is null-terminated and `icon` receives at most the one asked for. The
    // system icon needs no module.
    unsafe {
        let mut icon = null_mut();
        let found = ExtractIconExW(app.as_ptr(), 0, null_mut(), &mut icon, 1);
        if found == 0 || icon.is_null() {
            LoadIconW(null_mut(), IDI_APPLICATION)
        } else {
            icon
        }
    }
}

// Keep the app's white mark and alpha channel, recolor only the orange tile.
fn red_icon(icon: HICON) -> Option<HICON> {
    // SAFETY: GetIconInfo gives us private copies. The bitmap is checked for
    // 32-bit BGRA before reading exactly its reported byte count.
    unsafe {
        let mut info: ICONINFO = zeroed();
        if GetIconInfo(icon, &mut info) == 0 {
            return None;
        }
        let color = info.hbmColor;
        let result = (|| {
            let mut bitmap: BITMAP = zeroed();
            if GetObjectW(color, size_of::<BITMAP>() as i32, (&raw mut bitmap).cast()) == 0
                || bitmap.bmBitsPixel != 32
            {
                return None;
            }
            let len = bitmap.bmHeight.checked_mul(bitmap.bmWidthBytes)?;
            let mut bytes = vec![0u8; usize::try_from(len).ok()?];
            if GetBitmapBits(color, len, bytes.as_mut_ptr().cast()) != len {
                return None;
            }
            for pixel in bytes.as_chunks_mut::<4>().0 {
                let red = pixel[2];
                let blue = pixel[0];
                if red > blue {
                    let tint = blue + (red - blue) / 5;
                    pixel[0] = tint;
                    pixel[1] = tint;
                }
            }
            if SetBitmapBits(color, len as u32, bytes.as_ptr().cast()) != len {
                return None;
            }
            let tinted = CreateIconIndirect(&info);
            (!tinted.is_null()).then_some(tinted)
        })();
        DeleteObject(color);
        DeleteObject(info.hbmMask);
        result
    }
}

fn icon_data(window: HWND, tray: &Tray) -> NOTIFYICONDATAW {
    // SAFETY: the structure is plain data.
    let mut data: NOTIFYICONDATAW = unsafe { zeroed() };
    data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = window;
    data.uID = ICON_ID;
    data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    data.uCallbackMessage = FROM_ICON;
    data.hIcon = if tray.state.get() == ServiceState::Running {
        tray.icon
    } else {
        tray.offline
    };
    let tip = wide(TOOLTIP);
    data.szTip[..tip.len()].copy_from_slice(&tip);
    data
}

/// Failing is not fatal: with no taskbar yet, `TaskbarCreated` follows.
fn add_icon(window: HWND, tray: &Tray) {
    // SAFETY: the structure is complete and carries its size.
    unsafe { Shell_NotifyIconW(NIM_ADD, &icon_data(window, tray)) };
}

fn update_state(window: HWND, tray: &Tray) {
    let state = match observe::proxy_service(SERVICE) {
        Ok(Some(service))
            if service.running
                && observe::listeners().is_ok_and(|rows| {
                    rows.iter().any(|row| {
                        row.pid == service.pid
                            && row.address
                                == SocketAddr::from((
                                    Ipv4Addr::LOCALHOST,
                                    vk_core::status::PROXY_PORT,
                                ))
                    })
                }) =>
        {
            ServiceState::Running
        }
        Ok(Some(_)) => ServiceState::Stopped,
        _ => ServiceState::Unavailable,
    };
    if tray.state.replace(state) != state {
        // SAFETY: this updates only the icon owned by our window.
        unsafe { Shell_NotifyIconW(NIM_MODIFY, &icon_data(window, tray)) };
    }
}

fn repair(tray: &Tray) {
    let state = tray.state.get();
    let config = std::fs::read(tray.folder.join("service.conf"))
        .ok()
        .and_then(|bytes| ServiceConfig::parse_bytes(&bytes).ok());
    if !repairs(state, config.as_ref()) {
        return;
    }
    let bridge = SocketAddr::from((Ipv4Addr::LOCALHOST, UPDATE_BRIDGE_PORT));
    if TcpStream::connect_timeout(&bridge, Duration::from_millis(500)).is_ok()
        && let Ok(profile) = profiles::Profile::current()
    {
        // A locked or odd file is tried again next time.
        profile.repair();
    }
}

fn open_app(window: HWND, tray: &Tray, command: Command) {
    let app = &tray.app;
    let folder = app.parent().unwrap_or(&tray.folder);
    let mut program = Program::new(app);
    match command {
        Command::Advanced => {
            program.arg("--advanced");
        }
        Command::Exit => {
            program.arg("--exit");
        }
        Command::Open => {}
    }
    if let Err(error) = program.current_dir(folder).spawn() {
        let text = wide(crate::reason(&error));
        let title = wide(TOOLTIP);
        // SAFETY: both strings are null-terminated.
        unsafe { MessageBoxW(window, text.as_ptr(), title.as_ptr(), MB_ICONERROR) };
    }
}

/// Shows the menu at the pointer and returns what was chosen.
fn show_menu(window: HWND, tray: &Tray) -> Option<Command> {
    update_state(window, tray);
    let items = menu(tray.state.get());
    // SAFETY: the menu is destroyed before returning, and each string outlives its call.
    let chosen = unsafe {
        let popup = CreatePopupMenu();
        if popup.is_null() {
            return None;
        }
        for (id, item) in (1..).zip(items) {
            let flags = if item.command.is_some() {
                MF_STRING
            } else {
                MF_STRING | MF_GRAYED
            };
            AppendMenuW(popup, flags, id, wide(item.text).as_ptr());
        }
        let mut pointer: POINT = zeroed();
        GetCursorPos(&mut pointer);
        // Without these two the menu stays open when the user clicks elsewhere.
        SetForegroundWindow(window);
        let flags = TPM_RETURNCMD | TPM_RIGHTBUTTON;
        let chosen = TrackPopupMenu(popup, flags, pointer.x, pointer.y, 0, window, null());
        PostMessageW(window, WM_NULL, 0, 0);
        DestroyMenu(popup);
        chosen
    };
    let index = usize::try_from(chosen).ok()?.checked_sub(1)?;
    items.get(index)?.command
}

unsafe extern "system" fn handle(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: the pointer is null until `run` stores its `Tray`, which outlives the window.
    // Only shared access is taken, so the menu's own message loop may re-enter.
    let tray = unsafe {
        (GetWindowLongPtrW(window, GWLP_USERDATA) as *const c_void)
            .cast::<Tray>()
            .as_ref()
    };
    if let Some(tray) = tray {
        match message {
            FROM_ICON => match lparam as u32 {
                WM_RBUTTONUP => {
                    if let Some(command) = show_menu(window, tray) {
                        open_app(window, tray, command);
                    }
                }
                WM_LBUTTONUP => open_app(window, tray, Command::Open),
                _ => {}
            },
            WM_TIMER if wparam == 1 => {
                update_state(window, tray);
                repair(tray);
            }
            WM_TIMER => update_state(window, tray),
            WM_DESTROY => {
                // SAFETY: the structure names our icon; the second call ends the loop.
                unsafe {
                    Shell_NotifyIconW(NIM_DELETE, &icon_data(window, tray));
                    if tray.offline != tray.icon {
                        DestroyIcon(tray.offline);
                    }
                    PostQuitMessage(0);
                }
            }
            other if other == tray.taskbar_created => add_icon(window, tray),
            _ => {}
        }
    }
    // SAFETY: the arguments are the ones Windows passed in.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_app_is_the_one_setup_installs() {
        let app = std::path::Path::new(super::APP);
        assert_eq!(app.parent().unwrap(), "App");
        assert_eq!(app.file_name().unwrap(), "vasleshkon.exe");
    }
}
