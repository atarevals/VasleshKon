use prost::Message;
use vk_wire::{Cursor, accept_hello, decode_command, decode_host_frame, hello, v1::*};

fn client() -> Hello {
    hello("client-build", "")
}

fn host() -> Hello {
    hello("host-build", "e1")
}

fn refusal(ours: &Hello, frame: &[u8]) -> (ErrorCode, String) {
    let reply = *accept_hello(ours, frame).unwrap_err();
    let Some(reply::Result::Failure(failure)) = reply.result else {
        panic!("expected a failure");
    };
    (failure.code(), failure.field)
}

#[test]
fn each_end_accepts_the_other() {
    let peer = accept_hello(&client(), &host().encode_to_vec()).unwrap();
    assert_eq!(
        (peer.build.as_str(), peer.epoch.as_str()),
        ("host-build", "e1")
    );
    let peer = accept_hello(&host(), &client().encode_to_vec()).unwrap();
    assert_eq!(
        (peer.build.as_str(), peer.epoch.as_str()),
        ("client-build", "")
    );
}

#[test]
fn the_lower_minor_wins_whichever_end_is_newer() {
    for (ours, theirs) in [(3, 1), (1, 3), (2, 2)] {
        let mut local = client();
        local.protocol_minor = ours;
        let mut remote = host();
        remote.protocol_minor = theirs;
        let peer = accept_hello(&local, &remote.encode_to_vec()).unwrap();
        assert_eq!(peer.minor, ours.min(theirs));
    }
}

#[test]
fn another_major_or_abi_is_incompatible_whichever_end_is_newer() {
    type Change = fn(&mut Hello);
    let cases: [(&str, Change, Change); 2] = [
        (
            "abi_version",
            |h| h.abi_version += 1,
            |h| h.abi_version -= 1,
        ),
        (
            "protocol_major",
            |h| h.protocol_major += 1,
            |h| h.protocol_major -= 1,
        ),
    ];
    for (field, newer, older) in cases {
        for change in [newer, older] {
            for (ours, mut theirs) in [(client(), host()), (host(), client())] {
                change(&mut theirs);
                assert_eq!(
                    refusal(&ours, &theirs.encode_to_vec()),
                    (ErrorCode::IncompatibleVersion, field.into())
                );
            }
        }
    }
}

#[test]
fn a_command_in_place_of_hello_is_refused() {
    let command = Command {
        id: "c1".into(),
        expected_revision: 1,
        action: Some(command::Action::RefreshStatus(RefreshStatus {})),
    };
    let (code, field) = refusal(&host(), &command.encode_to_vec());
    assert_eq!(
        (code, field.as_str()),
        (ErrorCode::MalformedRequest, "hello")
    );
}

#[test]
fn a_host_without_an_epoch_is_refused() {
    let silent = hello("host-build", "");
    let (code, field) = refusal(&client(), &silent.encode_to_vec());
    assert_eq!(
        (code, field.as_str()),
        (ErrorCode::MalformedRequest, "epoch")
    );
}

#[test]
fn a_second_hello_is_refused_by_either_end() {
    let mut zeroed = host();
    zeroed.abi_version = 0;
    zeroed.protocol_major = 0;
    for second in [client(), host(), zeroed, Hello::default()] {
        let frame = second.encode_to_vec();
        assert!(decode_command(&frame).is_err(), "host took {second:?}");
        assert!(decode_host_frame(&frame).is_err(), "client took {second:?}");
    }
}

#[test]
fn damaged_hellos_never_panic() {
    let sample = host().encode_to_vec();
    for index in 0..sample.len() {
        let _ = accept_hello(&client(), &sample[..index]);
        let mut damaged = sample.clone();
        for value in 0..=u8::MAX {
            damaged[index] = value;
            let _ = accept_hello(&client(), &damaged);
        }
    }
}

#[test]
fn a_new_epoch_voids_old_sequence_numbers() {
    let mut cursor = Cursor::default();
    cursor.connect("e1");
    assert!(cursor.accept("e1", 5));
    assert!(!cursor.accept("e1", 5));
    assert!(!cursor.accept("e1", 4));

    // The same owner after a dropped pipe: old news stays old.
    cursor.connect("e1");
    assert!(!cursor.accept("e1", 5));

    cursor.connect("e2");
    assert!(!cursor.accept("e1", 9));
    assert!(cursor.accept("e2", 1));
}
