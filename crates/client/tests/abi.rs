use std::io;
use std::ptr::{dangling_mut, null, null_mut};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use prost::Message;
use vk_client::{
    Dispatcher, INTERNAL, INVALID_ARGUMENT, Machine, OK, invoke, vk_abi_version, vk_free,
};
use vk_core::links::Link;
use vk_core::ports::Observer;
use vk_core::reports::Clock;
use vk_core::status::Facts;
use vk_wire::{MAX_FRAME_BYTES, v1::*};

/// A clean machine whose hosts file changes on the third look.
#[derive(Default)]
struct Fake {
    looks: AtomicU32,
    panic_on_first: bool,
    opened: Arc<Mutex<Vec<Link>>>,
    no_browser: bool,
}

impl Observer for Fake {
    fn observe(&self) -> Facts {
        let look = self.looks.fetch_add(1, Ordering::Relaxed);
        assert!(!(self.panic_on_first && look == 0), "observer failed");
        let hosts = if look < 2 {
            ""
        } else {
            "# >>> VasleshKon BEGIN (generated automatically - do not edit)\n127.0.0.1 discord.com\n"
        };
        Facts {
            expected_exe: r"C:\Program Files\VasleshKon\VasleshKon-service.exe".into(),
            service: Ok(None),
            exe_present: Ok(false),
            config: Ok(None),
            hosts: Ok(hosts.into()),
            dns_rules: Ok(vec![]),
            adapters: Ok(vec![]),
            listeners: Ok(vec![]),
            processes: Ok(vec![]),
            windows_services: Ok(vec![]),
            running_drivers: Ok(vec![]),
            legacy_task: Ok(None),
            learned_method: Ok(None),
            setup_journal: Ok(None),
        }
    }
}

impl Machine for Fake {
    fn log_tail(&self) -> Vec<u8> {
        b"12:00:00 [+] discord.com connected\n12:00:03 [+] via 203.0.113.9\n\
          12:00:05 [!] updates.discord.com failed\n"
            .to_vec()
    }

    fn discord_logs(&self) -> Vec<String> {
        let line = r#"{"target":"updater","timestamp":"2026-01-02T12:00:00Z","level":"ERROR","message":"timed out"}"#;
        vec![line.into()]
    }

    fn clock(&self) -> Clock {
        // 2026-01-02T12:01:00Z
        Clock {
            unix_seconds: 1_767_355_260,
            offset_minutes: 0,
        }
    }

    fn windows_version(&self) -> String {
        "10.0.26200.0".into()
    }

    fn latest_release(&self) -> Option<String> {
        Some("v99.0.0".into())
    }

    fn open(&self, link: Link) -> io::Result<()> {
        if self.no_browser {
            return Err(io::Error::other("no browser"));
        }
        self.opened.lock().unwrap().push(link);
        Ok(())
    }
}

fn dispatcher(panic_on_first: bool) -> Dispatcher<Fake> {
    let fake = Fake {
        panic_on_first,
        ..Fake::default()
    };
    Dispatcher::new(fake, "e1".into())
}

fn command(action: command::Action) -> Vec<u8> {
    Command {
        id: "c1".into(),
        expected_revision: 0,
        action: Some(action),
    }
    .encode_to_vec()
}

fn refresh() -> Vec<u8> {
    command(command::Action::RefreshStatus(RefreshStatus {}))
}

/// Calls the boundary as C would, releasing the reply.
fn call(dispatcher: &Dispatcher<Fake>, request: &[u8]) -> Result<Reply, i32> {
    let (mut out, mut len) = (dangling_mut(), 7);
    // SAFETY: the request is a live slice and both outputs are locals.
    let status = unsafe {
        invoke(
            Some(dispatcher),
            request.as_ptr(),
            request.len(),
            &mut out,
            &mut len,
        )
    };
    if status != OK {
        assert!(out.is_null() && len == 0, "outputs left behind");
        return Err(status);
    }
    // SAFETY: `OK` hands over `len` bytes, released once right after the copy.
    let reply = unsafe { Reply::decode(std::slice::from_raw_parts(out, len)) };
    unsafe { vk_free(out, len) };
    Ok(reply.unwrap())
}

fn snapshot(dispatcher: &Dispatcher<Fake>) -> Snapshot {
    let reply = call(dispatcher, &refresh()).unwrap();
    assert_eq!(reply.command_id, "c1");
    match reply.result {
        Some(reply::Result::Snapshot(snapshot)) => snapshot,
        other => panic!("expected a snapshot, got {other:?}"),
    }
}

fn failure(request: &[u8]) -> Failure {
    match call(&dispatcher(false), request).unwrap().result {
        Some(reply::Result::Failure(failure)) => failure,
        other => panic!("expected a failure, got {other:?}"),
    }
}

#[test]
fn seq_grows_every_time_and_revision_only_on_change() {
    let dispatcher = dispatcher(false);
    let seen = [(); 4].map(|()| snapshot(&dispatcher));
    assert_eq!(seen.each_ref().map(|s| s.seq), [1, 2, 3, 4]);
    assert_eq!(seen.each_ref().map(|s| s.revision), [1, 1, 2, 2]);
    assert!(seen.iter().all(|s| s.epoch == "e1"));
    assert_eq!(seen[0].phase(), Phase::NotInstalled);
    assert!(seen[2].routes.as_ref().unwrap().hosts);
}

#[test]
fn commands_that_change_the_machine_are_unsupported() {
    let actions = [
        command::Action::Start(Start {}),
        command::Action::Stop(Stop {}),
        command::Action::Apply(Apply::default()),
        command::Action::Remove(Remove {}),
        command::Action::Answer(Answer::default()),
        command::Action::FixDiscord(FixDiscord {}),
        command::Action::SetSystemDns(SetSystemDns { cloudflare: true }),
        command::Action::ClearLog(ClearLog {}),
    ];
    for action in actions {
        let failure = failure(&command(action));
        assert_eq!(failure.code(), ErrorCode::Unsupported);
        assert!(!failure.retryable);
    }
    // The third look finds our hosts block, which the core rule alone would offer to remove.
    let dispatcher = dispatcher(false);
    let [_, _, installed] = [(); 3].map(|()| snapshot(&dispatcher));
    let expected = AvailableActions {
        setup: SetupAction::Repair.into(),
        ..Default::default()
    };
    assert_eq!(installed.actions, Some(expected));
}

fn answer(action: command::Action) -> reply::Result {
    let reply = call(&dispatcher(false), &command(action)).unwrap();
    reply.result.unwrap()
}

#[test]
fn reads_are_answered_without_changing_anything() {
    let reply::Result::Catalog(catalog) = answer(command::Action::GetCatalog(GetCatalog {})) else {
        panic!("no catalog");
    };
    let expected = Catalog {
        version: env!("CARGO_PKG_VERSION").into(),
        ..vk_wire::catalog()
    };
    assert_eq!(catalog, expected);

    let log = GetReport {
        kind: ReportKind::Log.into(),
    };
    let reply::Result::Report(text) = answer(command::Action::GetReport(log)) else {
        panic!("no log copy");
    };
    assert!(text.contains("12:00:03 [+] via "), "{text}");
    assert!(
        text.contains("12:00:05 [!] updates.discord.com failed"),
        "{text}"
    );
    assert!(!text.contains("203.0.113.9"), "an address got out: {text}");

    let draft = EvaluateDraft {
        draft: catalog.defaults,
    };
    let reply::Result::Draft(state) = answer(command::Action::EvaluateDraft(draft)) else {
        panic!("no draft state");
    };
    assert_eq!(state.setup(), SetupAction::Install);

    let issues = ReadLog { issues_only: true };
    let reply::Result::Log(log) = answer(command::Action::ReadLog(issues)) else {
        panic!("no log");
    };
    assert_eq!(log.rows.len(), 1);
    assert_eq!(log.rows[0].severity(), Severity::Bad);
    assert_eq!(log.rows[0].text, "updates.discord.com failed");
    assert_eq!(
        snapshot(&dispatcher(false)).latest_event,
        "12:00  updates.discord.com failed"
    );

    for (kind, expected) in [
        (ReportKind::Connection, "Windows: 10.0.26200.0"),
        (ReportKind::Discord, "Discord · Timeout"),
    ] {
        let report = GetReport { kind: kind.into() };
        let reply::Result::Report(text) = answer(command::Action::GetReport(report)) else {
            panic!("no report");
        };
        assert!(text.contains(expected), "{text}");
    }

    let newer = answer(command::Action::CheckUpdate(CheckUpdate {}));
    assert_eq!(newer, reply::Result::NewerRelease("v99.0.0".into()));
}

#[test]
fn a_read_with_missing_or_unknown_input_is_refused() {
    let mut unknown = vk_wire::catalog().defaults.unwrap();
    unknown.services = vec![9];
    for (action, code, field) in [
        (
            command::Action::EvaluateDraft(EvaluateDraft::default()),
            ErrorCode::MalformedRequest,
            "draft",
        ),
        (
            command::Action::EvaluateDraft(EvaluateDraft {
                draft: Some(unknown),
            }),
            ErrorCode::InvalidSelection,
            "services",
        ),
        (
            command::Action::GetReport(GetReport { kind: 7 }),
            ErrorCode::MalformedRequest,
            "kind",
        ),
    ] {
        let failure = failure(&command(action));
        assert_eq!((failure.code(), failure.field.as_str()), (code, field));
    }
}

#[test]
fn malformed_bytes_get_a_typed_failure() {
    for bytes in [&[0xff; 8][..], &[], &[0x0a, 0x02, b'c', b'1']] {
        assert_eq!(failure(bytes).code(), ErrorCode::MalformedRequest);
    }
}

#[test]
fn oversize_requests_are_refused_without_being_read() {
    // One readable byte behind each claimed length.
    for len in [MAX_FRAME_BYTES + 1, usize::MAX] {
        let (mut out, mut out_len) = (dangling_mut(), 7);
        // SAFETY: a length over the limit is rejected before the request is touched.
        let status = unsafe {
            invoke(
                Some(&dispatcher(false)),
                [0].as_ptr(),
                len,
                &mut out,
                &mut out_len,
            )
        };
        assert_eq!(status, INVALID_ARGUMENT);
        assert!(out.is_null() && out_len == 0);
    }
}

#[test]
fn null_pointers_are_rejected() {
    let dispatcher = dispatcher(false);
    let request = refresh();
    let (mut out, mut len) = (null_mut(), 0);
    let calls: [(*const u8, *mut *mut u8, *mut usize); 3] = [
        (null(), &mut out, &mut len),
        (request.as_ptr(), null_mut(), &mut len),
        (request.as_ptr(), &mut out, null_mut()),
    ];
    for (request_ptr, out_ptr, out_len) in calls {
        // SAFETY: every non-null pointer here is valid.
        let status = unsafe {
            invoke(
                Some(&dispatcher),
                request_ptr,
                request.len(),
                out_ptr,
                out_len,
            )
        };
        assert_eq!(status, INVALID_ARGUMENT);
    }
    // SAFETY: a null pointer is ignored.
    unsafe { vk_free(null_mut(), 1) };
}

#[test]
fn a_panic_stops_at_the_boundary_and_the_next_call_works() {
    let dispatcher = dispatcher(true);
    assert_eq!(call(&dispatcher, &refresh()), Err(INTERNAL));
    assert_eq!(snapshot(&dispatcher).seq, 1);
}

#[test]
fn the_abi_version_matches_the_contract() {
    assert_eq!(vk_abi_version(), vk_wire::ABI_VERSION);
}

fn open_link(dispatcher: &Dispatcher<Fake>, link: i32) -> reply::Result {
    let request = command(command::Action::OpenLink(OpenLink { link }));
    call(dispatcher, &request).unwrap().result.unwrap()
}

#[test]
fn a_known_link_opens_its_page_and_replies_with_the_state() {
    let fake = Fake::default();
    let opened = Arc::clone(&fake.opened);
    let dispatcher = Dispatcher::new(fake, "e1".into());
    for link in [
        vk_wire::v1::Link::Repository,
        vk_wire::v1::Link::Question,
        vk_wire::v1::Link::ConnectionIssue,
        vk_wire::v1::Link::LatestRelease,
    ] {
        let result = open_link(&dispatcher, link.into());
        assert!(matches!(result, reply::Result::Snapshot(_)), "{link:?}");
    }
    assert_eq!(*opened.lock().unwrap(), Link::ALL);
}

#[test]
fn an_unknown_link_is_refused_and_nothing_opens() {
    let fake = Fake::default();
    let opened = Arc::clone(&fake.opened);
    let dispatcher = Dispatcher::new(fake, "e1".into());
    for link in [0, 5, -1, i32::MAX] {
        let reply::Result::Failure(failure) = open_link(&dispatcher, link) else {
            panic!("{link} was accepted");
        };
        assert_eq!(failure.code(), ErrorCode::MalformedRequest, "{link}");
        assert_eq!(failure.field, "link");
    }
    assert!(opened.lock().unwrap().is_empty());
}

#[test]
fn a_browser_that_cannot_open_is_a_failure() {
    let fake = Fake {
        no_browser: true,
        ..Fake::default()
    };
    let dispatcher = Dispatcher::new(fake, "e1".into());
    let repository = vk_wire::v1::Link::Repository.into();
    let reply::Result::Failure(failure) = open_link(&dispatcher, repository) else {
        panic!("reported success");
    };
    assert_eq!(failure.code(), ErrorCode::Internal);
    assert_eq!(failure.detail, "no browser");
}
