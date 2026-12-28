//! Version negotiation. The first frame in each direction is a `Hello`.
//!
//! A second `Hello` needs no check of its own: it never decodes as a later message.

use prost::Message;

use crate::{ABI_VERSION, PROTOCOL_MAJOR, PROTOCOL_MINOR, refusal, v1};

/// What the two ends agreed on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Peer {
    /// The lower of the two protocol minors.
    pub minor: u32,
    pub build: String,
    /// Empty when the peer is a client.
    pub epoch: String,
}

/// This end's first frame. Only the host owns state, so a client passes no epoch.
pub fn hello(build: &str, epoch: &str) -> v1::Hello {
    v1::Hello {
        abi_version: ABI_VERSION,
        protocol_major: PROTOCOL_MAJOR,
        protocol_minor: PROTOCOL_MINOR,
        build: build.into(),
        epoch: epoch.into(),
    }
}

/// Checks the first frame from the other end. The error is a ready reply: the host sends it
/// in a `HostFrame`, a client hands it to its caller. Then close the pipe.
pub fn accept_hello(ours: &v1::Hello, frame: &[u8]) -> Result<Peer, Box<v1::Reply>> {
    use v1::ErrorCode::{IncompatibleVersion, MalformedRequest};

    let refuse = |code, field, detail| refusal(String::new(), code, field, detail);
    let peer = v1::Hello::decode(frame)
        .map_err(|error| refuse(MalformedRequest, "hello", error.to_string()))?;
    let versions = [
        ("abi_version", ours.abi_version, peer.abi_version),
        ("protocol_major", ours.protocol_major, peer.protocol_major),
    ];
    for (field, ours, theirs) in versions {
        if ours != theirs {
            let detail = format!("peer has {theirs}, this build has {ours}");
            return Err(refuse(IncompatibleVersion, field, detail));
        }
    }
    if ours.epoch.is_empty() && peer.epoch.is_empty() {
        let detail = "the host sent no epoch".into();
        return Err(refuse(MalformedRequest, "epoch", detail));
    }
    Ok(Peer {
        minor: ours.protocol_minor.min(peer.protocol_minor),
        build: peer.build,
        epoch: peer.epoch,
    })
}

/// The newest event seen. It outlives a connection, so a reconnect cannot replay old news.
#[derive(Debug, Default)]
pub struct Cursor {
    epoch: String,
    seq: u64,
}

impl Cursor {
    /// Call with the epoch of each host `Hello`. A new one voids the old sequence numbers.
    pub fn connect(&mut self, epoch: &str) {
        if self.epoch != epoch {
            self.epoch = epoch.into();
            self.seq = 0;
        }
    }

    /// False for another epoch, or a `seq` that is not newer.
    pub fn accept(&mut self, epoch: &str, seq: u64) -> bool {
        let newer = epoch == self.epoch && seq > self.seq;
        if newer {
            self.seq = seq;
        }
        newer
    }
}
