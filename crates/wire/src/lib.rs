//! Generated wire types and their mapping to core types.

mod frame;
mod hello;
mod messages;
mod snapshot;

use prost::Message;

pub use frame::{FrameError, FrameReader, encode_frame};
pub use hello::{Cursor, Peer, accept_hello, hello};
pub use messages::{
    catalog, from_draft, from_link, to_draft_state, to_line, to_log_view, to_question,
};
pub use snapshot::to_snapshot;

/// Types generated from `contract/v1.proto`. Regenerate with `tools/generate.ps1`.
pub mod v1 {
    include!("generated/vk.v1.rs");
}

pub const ABI_VERSION: u32 = 1;
pub const PROTOCOL_MAJOR: u32 = 1;
pub const PROTOCOL_MINOR: u32 = 0;

/// Largest encoded message either side may send, without any transport length prefix.
pub const MAX_FRAME_BYTES: usize = 64 * 1024;
pub const MAX_COMMAND_ID_BYTES: usize = 64;

/// Decodes one untrusted command. The error is a ready reply that names the bad field, and
/// carries the command id unless the id itself could not be read or is too long.
pub fn decode_command(frame: &[u8]) -> Result<v1::Command, Box<v1::Reply>> {
    if frame.len() > MAX_FRAME_BYTES {
        let detail = format!("{} bytes exceeds {MAX_FRAME_BYTES}", frame.len());
        return Err(malformed(String::new(), "frame", detail));
    }
    let command = v1::Command::decode(frame)
        .map_err(|error| malformed(String::new(), "frame", error.to_string()))?;
    if command.id.is_empty() {
        return Err(malformed(command.id, "id", "command id is empty".into()));
    }
    if command.id.len() > MAX_COMMAND_ID_BYTES {
        let detail = format!("command id exceeds {MAX_COMMAND_ID_BYTES} bytes");
        return Err(malformed(String::new(), "id", detail));
    }
    // An action added by a newer protocol also lands here, because prost drops unknown fields.
    if command.action.is_none() {
        let detail = "action is missing or unknown".into();
        return Err(malformed(command.id, "action", detail));
    }
    Ok(command)
}

/// The body of one host frame. Every message the host sends after its Hello goes through here.
pub fn encode_host_frame(kind: v1::host_frame::Kind) -> Vec<u8> {
    v1::HostFrame { kind: Some(kind) }.encode_to_vec()
}

/// Decodes one frame the host sent after its Hello, which makes a second Hello an error.
/// After an error the pipe can no longer be trusted.
pub fn decode_host_frame(frame: &[u8]) -> Result<v1::host_frame::Kind, Box<v1::Reply>> {
    let refuse = |detail: String| malformed(String::new(), "frame", detail);
    if frame.len() > MAX_FRAME_BYTES {
        let detail = format!("{} bytes exceeds {MAX_FRAME_BYTES}", frame.len());
        return Err(refuse(detail));
    }
    let host = v1::HostFrame::decode(frame).map_err(|error| refuse(error.to_string()))?;
    host.kind
        .ok_or_else(|| refuse("neither a reply nor an event".into()))
}

fn malformed(command_id: String, field: &str, detail: String) -> Box<v1::Reply> {
    refusal(command_id, v1::ErrorCode::MalformedRequest, field, detail)
}

fn refusal(command_id: String, code: v1::ErrorCode, field: &str, detail: String) -> Box<v1::Reply> {
    Box::new(v1::Reply {
        command_id,
        result: Some(v1::reply::Result::Failure(v1::Failure {
            code: code.into(),
            field: field.into(),
            detail,
            ..Default::default()
        })),
    })
}
