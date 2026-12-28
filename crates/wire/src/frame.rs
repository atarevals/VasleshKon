//! Pipe framing: a 4-byte little-endian length, then that many bytes of body.

use std::fmt;

use crate::MAX_FRAME_BYTES;

const HEADER_BYTES: usize = 4;

/// The stream cannot be resynchronised after any of these, so close the pipe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameError {
    Empty,
    TooLarge(usize),
    /// The stream ended inside a frame.
    Truncated,
}

impl fmt::Display for FrameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => write!(f, "empty frame"),
            Self::TooLarge(len) => write!(f, "frame of {len} bytes exceeds {MAX_FRAME_BYTES}"),
            Self::Truncated => write!(f, "stream ended inside a frame"),
        }
    }
}

impl std::error::Error for FrameError {}

fn check(len: usize) -> Result<usize, FrameError> {
    match len {
        0 => Err(FrameError::Empty),
        1..=MAX_FRAME_BYTES => Ok(len),
        _ => Err(FrameError::TooLarge(len)),
    }
}

pub fn encode_frame(body: &[u8]) -> Result<Vec<u8>, FrameError> {
    let len = check(body.len())?;
    Ok([&(len as u32).to_le_bytes()[..], body].concat())
}

/// Reassembles frames from reads of any size, holding at most one of them.
#[derive(Debug, Default)]
pub struct FrameReader {
    header: [u8; HEADER_BYTES],
    header_len: usize,
    body: Vec<u8>,
}

impl FrameReader {
    /// Takes bytes from the front of `input` and returns a body once one is whole.
    /// `None` means `input` is used up. An error repeats on every later call.
    pub fn read(&mut self, input: &mut &[u8]) -> Result<Option<Vec<u8>>, FrameError> {
        let take = input.len().min(HEADER_BYTES - self.header_len);
        let (head, rest) = input.split_at(take);
        self.header[self.header_len..][..take].copy_from_slice(head);
        self.header_len += take;
        *input = rest;
        if self.header_len < HEADER_BYTES {
            return Ok(None);
        }
        // Checked before the body gets any memory.
        let len = check(u32::from_le_bytes(self.header) as usize)?;
        self.body.reserve_exact(len - self.body.len());
        let (body, rest) = input.split_at(input.len().min(len - self.body.len()));
        self.body.extend_from_slice(body);
        *input = rest;
        if self.body.len() < len {
            return Ok(None);
        }
        self.header_len = 0;
        Ok(Some(std::mem::take(&mut self.body)))
    }

    /// Call when the stream ends.
    pub fn finish(&self) -> Result<(), FrameError> {
        match self.header_len {
            0 => Ok(()),
            _ => Err(FrameError::Truncated),
        }
    }
}
