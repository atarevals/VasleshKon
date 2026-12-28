//! Opens one of our pages in the user's default browser, as whoever runs the caller.

use std::io;
use std::ptr::{null, null_mut};

use vk_core::links::Link;
use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

pub fn open(link: Link) -> io::Result<()> {
    let verb = wide("open");
    let address = wide(link.address());
    // The shell may hand the address to a COM extension. A thread with another model keeps it.
    // SAFETY: no reserved argument.
    let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
    // SAFETY: both strings are NUL terminated and outlive the call, the rest may be null.
    let result = unsafe {
        ShellExecuteW(
            null_mut(),
            verb.as_ptr(),
            address.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    };
    // Up to 32 is an error code, anything above is success.
    let opened = if result as usize > 32 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    };
    if com.is_ok() {
        // SAFETY: balances the successful call above.
        unsafe { CoUninitialize() };
    }
    opened
}
