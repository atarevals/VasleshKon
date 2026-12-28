//! Windows facts and effects. Product decisions stay in `vk-core`.

#[cfg(windows)]
pub mod backend;
#[cfg(windows)]
pub mod bridge;
#[cfg(windows)]
pub mod control;
#[cfg(windows)]
pub mod desktop;
#[cfg(windows)]
pub mod diagnose;
#[cfg(windows)]
pub mod dns;
#[cfg(windows)]
pub mod dns_policy;
#[cfg(windows)]
mod dns_windows;
#[cfg(windows)]
pub mod elevate;
#[cfg(windows)]
pub mod helper;
#[cfg(windows)]
pub mod links;
#[cfg(windows)]
pub mod lookup;
#[cfg(windows)]
pub mod observe;
#[cfg(windows)]
pub mod owner;
#[cfg(windows)]
mod package;
#[cfg(windows)]
pub mod pipe;
#[cfg(windows)]
pub mod profiles;
#[cfg(windows)]
pub mod routing;
#[cfg(windows)]
pub mod service;
#[cfg(windows)]
pub mod setup;
#[cfg(windows)]
pub mod tasks;
#[cfg(windows)]
pub mod tls;
#[cfg(windows)]
pub mod transport;
#[cfg(windows)]
pub mod tray;
#[cfg(windows)]
pub mod updates;
#[cfg(windows)]
pub mod voice;
#[cfg(windows)]
mod voice_watch;

/// The text of an error as Windows words it, without the code Rust adds and the last full stop,
/// so it fits into a sentence. The original's messages have none either.
#[cfg(windows)]
pub fn reason(error: &std::io::Error) -> String {
    let text = error.to_string();
    let code = error
        .raw_os_error()
        .map(|code| format!(" (os error {code})"));
    match code.and_then(|code| text.strip_suffix(&code).map(str::to_owned)) {
        Some(plain) => plain.trim_end_matches('.').to_owned(),
        None => text,
    }
}

#[cfg(all(test, windows))]
mod tests {
    use std::io::Error;

    #[test]
    fn a_windows_error_reads_as_part_of_a_sentence() {
        let text = super::reason(&Error::from_raw_os_error(10048));
        assert!(!text.contains("os error") && !text.ends_with('.'), "{text}");
        assert_eq!(
            super::reason(&Error::other("Left as it is.")),
            "Left as it is."
        );
    }
}
