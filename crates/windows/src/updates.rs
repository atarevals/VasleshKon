//! Reads the latest release over HTTPS (B-019). `vk_core::updates` decides whether it is newer.
//! The request holds nothing about this computer.

use std::io;
use std::net::{SocketAddr, ToSocketAddrs};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use serde_json::Value;
use vk_core::updates::{LATEST_RELEASE_API, MAX_RESPONSE_BYTES, user_agent};

use crate::lookup::{Times, https_fetch};
use crate::tls::TlsClient;

/// Name lookup, connection and reply together.
const WHOLE: Duration = Duration::from_secs(5);

/// The tag of the latest release, or `None` when it cannot be read in time. A redirect is not
/// followed, so no other host is ever asked.
pub fn latest_tag(current: &str) -> Option<String> {
    let request = request(current)?;
    let (answer, wait) = mpsc::channel();
    // The system's name lookup has no time limit of its own, so the wait sets one.
    thread::spawn(move || {
        let _ = answer.send(tag_of(exchange(&request)));
    });
    wait.recv_timeout(WHOLE).ok().flatten()
}

fn host_and_path() -> Option<(&'static str, &'static str)> {
    LATEST_RELEASE_API.strip_prefix("https://")?.split_once('/')
}

fn request(current: &str) -> Option<String> {
    let (host, path) = host_and_path()?;
    Some(format!(
        "GET /{path} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: {}\r\n\
         Accept: application/vnd.github+json\r\nConnection: close\r\n\r\n",
        user_agent(current)
    ))
}

fn exchange(request: &str) -> io::Result<(u16, Vec<u8>)> {
    let (host, _) = host_and_path().ok_or(io::ErrorKind::InvalidInput)?;
    let address = (host, 443)
        .to_socket_addrs()?
        .find_map(|address| match address {
            SocketAddr::V4(v4) => Some(v4),
            SocketAddr::V6(_) => None,
        })
        .ok_or(io::ErrorKind::NotFound)?;
    let times = Times {
        whole: WHOLE,
        read: WHOLE,
    };
    https_fetch(
        &TlsClient::new()?,
        address,
        host,
        request,
        times,
        MAX_RESPONSE_BYTES,
    )
}

fn tag_of(reply: io::Result<(u16, Vec<u8>)>) -> Option<String> {
    let Ok((200, body)) = reply else {
        return None;
    };
    let release: Value = serde_json::from_slice(&body).ok()?;
    Some(release.get("tag_name")?.as_str()?.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_request_names_the_one_address_and_nothing_about_this_computer() {
        assert_eq!(
            request("3.0.0").unwrap(),
            "GET /repos/atarevals/VasleshKon/releases/latest HTTP/1.1\r\n\
             Host: api.github.com\r\nUser-Agent: VasleshKon/3.0.0\r\n\
             Accept: application/vnd.github+json\r\nConnection: close\r\n\r\n"
        );
    }

    #[test]
    fn only_a_plain_answer_with_a_tag_counts() {
        let reply = |status, body: &str| tag_of(Ok((status, body.into())));
        assert_eq!(
            reply(200, r#"{"tag_name":"v3.1.0"}"#).as_deref(),
            Some("v3.1.0")
        );
        // A redirect is an answer like any other: nothing is followed.
        assert_eq!(reply(301, r#"{"tag_name":"v9"}"#), None);
        for body in ["", "{}", r#"{"tag_name":7}"#, "<html>", "[1]"] {
            assert_eq!(reply(200, body), None, "{body}");
        }
        assert_eq!(tag_of(Err(io::ErrorKind::TimedOut.into())), None);
    }
}
