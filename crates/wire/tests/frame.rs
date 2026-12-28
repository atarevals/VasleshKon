use prost::Message;
use vk_wire::{
    FrameError, FrameReader, MAX_FRAME_BYTES, decode_host_frame, encode_frame, encode_host_frame,
    v1::{host_frame::Kind, *},
};

fn accepted(operation_id: &str) -> Reply {
    Reply {
        command_id: "c1".into(),
        result: Some(reply::Result::Accepted(Accepted {
            operation_id: operation_id.into(),
        })),
    }
}

#[test]
fn an_accepted_reply_never_reads_as_a_confirmed_event() {
    for operation_id in ["", "op1", "discord"] {
        let reply = accepted(operation_id);
        // Without the wrapper the same bytes are a believable event.
        let bare = Event::decode(reply.encode_to_vec().as_slice()).unwrap();
        assert!(matches!(bare.payload, Some(event::Payload::Confirmed(_))));

        let body = encode_host_frame(Kind::Reply(reply.clone()));
        assert_eq!(decode_host_frame(&body), Ok(Kind::Reply(reply)));
    }
}

#[test]
fn events_keep_their_kind_and_bad_bodies_are_refused() {
    let event = Event {
        epoch: "e1".into(),
        seq: 2,
        operation_id: "op1".into(),
        payload: Some(event::Payload::Progress(Phase::Starting.into())),
    };
    let body = encode_host_frame(Kind::Event(event.clone()));
    assert_eq!(decode_host_frame(&body), Ok(Kind::Event(event)));

    // Empty, an unknown kind, junk and an oversized body.
    for bad in [
        vec![],
        vec![0x9a, 0x06, 0x00],
        vec![0xff; 8],
        vec![0; MAX_FRAME_BYTES + 1],
    ] {
        assert!(decode_host_frame(&bad).is_err(), "{} bytes", bad.len());
    }
    for index in 0..body.len() {
        let _ = decode_host_frame(&body[..index]);
        let mut damaged = body.clone();
        for value in 0..=u8::MAX {
            damaged[index] = value;
            let _ = decode_host_frame(&damaged);
        }
    }
}

fn bodies() -> [Vec<u8>; 3] {
    [vec![7], b"hello".to_vec(), vec![0xab; 300]]
}

fn stream() -> Vec<u8> {
    bodies()
        .iter()
        .flat_map(|body| encode_frame(body).unwrap())
        .collect()
}

fn feed(
    reader: &mut FrameReader,
    mut input: &[u8],
    out: &mut Vec<Vec<u8>>,
) -> Result<(), FrameError> {
    while let Some(body) = reader.read(&mut input)? {
        out.push(body);
    }
    assert!(input.is_empty(), "bytes left unread");
    Ok(())
}

fn read_chunks<'a>(chunks: impl IntoIterator<Item = &'a [u8]>) -> Vec<Vec<u8>> {
    let mut reader = FrameReader::default();
    let mut out = Vec::new();
    for chunk in chunks {
        feed(&mut reader, chunk, &mut out).unwrap();
    }
    assert_eq!(reader.finish(), Ok(()));
    out
}

#[test]
fn the_length_is_little_endian() {
    assert_eq!(encode_frame(&[9, 8]).unwrap(), [2, 0, 0, 0, 9, 8]);
}

#[test]
fn any_split_of_the_stream_gives_the_same_frames() {
    let stream = stream();
    for first in 0..=stream.len() {
        for second in first..=stream.len() {
            let chunks = [&stream[..first], &stream[first..second], &stream[second..]];
            assert_eq!(read_chunks(chunks), bodies(), "split at {first}, {second}");
        }
    }
    assert_eq!(read_chunks(stream.chunks(1)), bodies());
}

#[test]
fn only_a_frame_boundary_is_a_clean_end() {
    let stream = stream();
    let mut boundaries = vec![0];
    for body in bodies() {
        boundaries.push(boundaries.last().unwrap() + 4 + body.len());
    }
    for end in 0..=stream.len() {
        let mut reader = FrameReader::default();
        feed(&mut reader, &stream[..end], &mut Vec::new()).unwrap();
        let expected = if boundaries.contains(&end) {
            Ok(())
        } else {
            Err(FrameError::Truncated)
        };
        assert_eq!(reader.finish(), expected, "ended at {end}");
    }
}

#[test]
fn bad_lengths_are_refused_from_the_header_alone_and_stay_refused() {
    let over = MAX_FRAME_BYTES + 1;
    let cases = [
        (0, FrameError::Empty),
        (over as u32, FrameError::TooLarge(over)),
        (u32::MAX, FrameError::TooLarge(u32::MAX as usize)),
    ];
    for (len, error) in cases {
        let mut reader = FrameReader::default();
        let header = len.to_le_bytes();
        assert_eq!(reader.read(&mut &header[..]), Err(error));
        // A good frame afterwards cannot revive the stream.
        let good = encode_frame(&[1]).unwrap();
        assert_eq!(reader.read(&mut &good[..]), Err(error));
    }
}

#[test]
fn the_size_limit_is_inclusive_for_both_directions() {
    let largest = vec![1; MAX_FRAME_BYTES];
    let framed = encode_frame(&largest).unwrap();
    assert_eq!(read_chunks(framed.chunks(4096)), [largest]);
    assert_eq!(
        encode_frame(&vec![1; MAX_FRAME_BYTES + 1]),
        Err(FrameError::TooLarge(MAX_FRAME_BYTES + 1))
    );
    assert_eq!(encode_frame(&[]), Err(FrameError::Empty));
}

#[test]
fn damaged_streams_never_panic() {
    let stream = stream();
    for index in 0..stream.len() {
        let mut damaged = stream.clone();
        for value in 0..=u8::MAX {
            damaged[index] = value;
            let mut reader = FrameReader::default();
            for chunk in damaged.chunks(3) {
                if feed(&mut reader, chunk, &mut Vec::new()).is_err() {
                    break;
                }
            }
            let _ = reader.finish();
        }
    }
}
