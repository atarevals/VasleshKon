//! The release check (B-019). The caller does the request and decodes the JSON.

use std::time::Duration;

/// The only address the check reads.
pub const LATEST_RELEASE_API: &str =
    "https://api.github.com/repos/atarevals/VasleshKon/releases/latest";
/// Where the user is sent to download. Nothing is installed automatically.
pub const RELEASES_PAGE: &str = "https://github.com/atarevals/VasleshKon/releases/latest";
pub const TIMEOUT: Duration = Duration::from_secs(6);
pub const MAX_RESPONSE_BYTES: usize = 512 * 1024;

pub fn user_agent(current: &str) -> String {
    format!("VasleshKon/{current}")
}

/// `tag_name` when it names a later version than `current`. Anything unreadable is ignored.
pub fn newer_release<'a>(tag_name: &'a str, current: &str) -> Option<&'a str> {
    let latest = version(tag_name.trim_start_matches('v'))?;
    (latest > version(current)?).then_some(tag_name)
}

/// Two to four numbers, compared as .NET's `Version`: a missing part is lower than zero.
fn version(text: &str) -> Option<[i32; 4]> {
    let mut parts = [-1; 4];
    let mut count = 0;
    for part in text.split('.') {
        let number: i32 = part.trim().parse().ok()?;
        *parts.get_mut(count)? = (number >= 0).then_some(number)?;
        count += 1;
    }
    (count >= 2).then_some(parts)
}
