//! Direct-first media recovery for Discord voice and screen sharing.
use std::net::SocketAddrV4;

pub fn ping_target(line: &str) -> Option<SocketAddrV4> {
    let (_, fields) = line.split_once("Sending ping to ")?;
    let (peer, seq) = fields.split_once(", seq: ")?;
    seq.trim().parse::<u32>().ok()?;
    let peer = peer.parse::<SocketAddrV4>().ok()?;
    let ip = *peer.ip();
    (crate::resolver::is_public(ip) && !ip.is_documentation() && peer.port() >= 1024)
        .then_some(peer)
}

/// A stream can fail during UDP discovery, before Discord sends a single ping.
/// Use the tagged state transition once, not the duplicate JS/transport events.
#[derive(Default)]
pub struct Fallback {
    channels: [Option<SocketAddrV4>; 2],
    misses: std::collections::HashMap<SocketAddrV4, u8>,
    active: Vec<SocketAddrV4>,
    pub stream_failures: usize,
    pub stream_connected: usize,
}

fn peer(s: &str) -> Option<SocketAddrV4> {
    let a = s.parse::<SocketAddrV4>().ok()?;
    let ip = *a.ip();
    (crate::resolver::is_public(ip) && !ip.is_documentation() && a.port() >= 1024).then_some(a)
}

impl Fallback {
    pub fn targets(&self) -> Vec<SocketAddrV4> {
        self.active.clone()
    }
    fn activate(&mut self, addr: SocketAddrV4) {
        if !self.active.contains(&addr) {
            if self.active.len() >= 4 {
                self.active.remove(0);
            }
            self.active.push(addr);
        }
    }

    pub fn feed(&mut self, line: &str) {
        for (i, tag) in ["default", "stream"].into_iter().enumerate() {
            if let Some((_, rest)) =
                line.split_once(&format!("[Connection({tag})] Creating connection to "))
            {
                self.channels[i] = rest.split_whitespace().next().and_then(peer);
                return;
            }
            if line.contains(&format!(", {tag})] RTC connection state: ")) {
                if line.ends_with("=> NO_ROUTE") {
                    self.stream_failures += i;
                    if let Some(addr) = self.channels[i].take() {
                        self.activate(addr)
                    }
                } else if line.ends_with("=> RTC_CONNECTED") {
                    self.stream_connected += i;
                } else if line.ends_with("=> RTC_DISCONNECTED") {
                    self.channels[i] = None;
                }
                return;
            }
        }
        let (rest, miss) = if let Some((_, s)) = line.split_once("Ping timeout from: ") {
            (s, true)
        } else if let Some((_, s)) = line.split_once("Ping received from ") {
            (s, false)
        } else {
            return;
        };
        let Some((address, seq)) = rest.split_once(", seq: ") else {
            return;
        };
        let Some(addr) = peer(address) else { return };
        if seq
            .split(',')
            .next()
            .and_then(|s| s.parse::<u32>().ok())
            .is_none()
        {
            return;
        }
        if miss {
            if self.misses.len() >= 16 {
                self.misses.clear()
            }
            let count = self.misses.entry(addr).or_default();
            *count = count.saturating_add(1);
            if *count >= 2 {
                self.activate(addr);
            }
        } else {
            self.misses.remove(&addr);
        }
    }
}

/// Keep the ECN bits. The caller repairs the IPv4 header checksum before sending.
pub fn normalize_priority(packet: &mut [u8], target: SocketAddrV4, ports: &[u16]) -> bool {
    if packet.len() < 28
        || packet[0] != 0x45
        || !matches!(packet[1] >> 2, 34 | 36 | 38 | 46)
        || packet[9] != 17
        || packet[16..20] != target.ip().octets()
        || u16::from_be_bytes([packet[6], packet[7]]) & 0x3fff != 0
        || u16::from_be_bytes([packet[2], packet[3]]) as usize != packet.len()
        || u16::from_be_bytes([packet[24], packet[25]]) as usize != packet.len() - 20
        || !ports.contains(&u16::from_be_bytes([packet[20], packet[21]]))
        || packet[22..24] != target.port().to_be_bytes()
    {
        return false;
    }
    packet[1] &= 3;
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn live_fails_before_the_first_ping_and_voice_remains_independent() {
        let mut f = Fallback::default();
        let live = "1.1.1.1:19318".parse().unwrap();
        let voice = "1.1.1.1:19335".parse().unwrap();
        f.feed("[Connection(stream)] Creating connection to 1.1.1.1:19318 with audio ssrc: 123");
        assert!(f.targets().is_empty());
        f.feed("[RTCConnection(123, stream)] RTC connection state: RTC_CONNECTING => NO_ROUTE");
        assert_eq!(f.targets(), vec![live]);
        f.feed("Ping timeout from: 1.1.1.1:19335, seq: 1");
        assert_eq!(f.targets(), vec![live]);
        f.feed("Ping received from 1.1.1.1:19335, seq: 2, rtt: 64");
        f.feed("Ping timeout from: 1.1.1.1:19335, seq: 3");
        assert_eq!(f.targets(), vec![live]);
        f.feed("Ping timeout from: 1.1.1.1:19335, seq: 4");
        assert!(f.targets().contains(&voice));
        f.feed("Ping received from 1.1.1.1:19335, seq: 5, rtt: 62");
        assert_eq!(f.targets().len(), 2);
    }
    #[test]
    fn only_public_voice_ping_destinations() {
        assert!(ping_target("Sending ping to 10.0.0.1:19304, seq: 4").is_none());
        assert!(ping_target("Sending ping to 127.0.0.1:19304, seq: 4").is_none());
        assert!(ping_target("Sending ping to 1.1.1.1:53, seq: 4").is_none());
        assert!(ping_target("Sending ping to 1.1.1.1:19304, seq: 4").is_some());
    }
    #[test]
    fn only_media_priorities_change_and_ecn_and_body_survive() {
        let peer = "1.1.1.1:19304".parse().unwrap();
        let mut data = [0u8; 32];
        data[0] = 0x45;
        data[1] = 187;
        data[3] = 32;
        data[9] = 17;
        data[16..20].fill(1);
        data[20..22].copy_from_slice(&50001u16.to_be_bytes());
        data[22..24].copy_from_slice(&19304u16.to_be_bytes());
        data[25] = 12;
        data[28..].fill(42);
        for i in [0, 1, 3, 6, 9, 16, 20, 22, 25] {
            let mut bad = data;
            bad[i] ^= 8;
            let before = bad;
            assert!(!normalize_priority(&mut bad, peer, &[50001]));
            assert_eq!(bad, before);
        }
        assert!(!normalize_priority(&mut data, peer, &[50002]));
        for dscp in [0, 8, 32, 34, 36, 38, 46, 48] {
            let mut stream = data;
            stream[1] = (dscp << 2) | 2;
            assert_eq!(
                normalize_priority(&mut stream, peer, &[50001]),
                matches!(dscp, 34 | 36 | 38 | 46)
            );
            assert_eq!(stream[1] & 3, 2);
        }
        let before = data;
        assert!(normalize_priority(&mut data, peer, &[50001]));
        assert_eq!(data[1], 3);
        assert_eq!(&data[2..], &before[2..]);
    }
}
