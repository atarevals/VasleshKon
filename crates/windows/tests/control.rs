//! On this host the tests end only processes they started and never change a service.
//! The ignored `vm_` tests are run by `tests/vm/preflight/check.ps1` in a disposable VM.
#![cfg(windows)]

use std::process::{Child, Command, Stdio};

use vk_core::preflight::Target;
use vk_windows::control::*;

/// A harmless process of our own, ended when the test is done with it.
struct Sleeper(Child);

impl Sleeper {
    fn new() -> Self {
        let child = Command::new("ping")
            .args(["-n", "60", "127.0.0.1"])
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        Self(child)
    }

    fn running(&mut self) -> bool {
        self.0.try_wait().unwrap().is_none()
    }

    fn target(&self) -> Target {
        let pid = self.0.id();
        let started = process_started(pid).unwrap();
        Target::Process { pid, started }
    }
}

impl Drop for Sleeper {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn service(name: &str) -> Target {
    Target::Service { name: name.into() }
}

#[test]
fn the_version_is_the_real_one() {
    let version = windows_version();
    let ver = Command::new("cmd").args(["/c", "ver"]).output().unwrap();
    let ver = String::from_utf8_lossy(&ver.stdout);
    let expected = format!("{}.{}.{}.", version.major, version.minor, version.build);
    assert!(ver.contains(&expected), "{expected} not in {ver}");
}

#[test]
fn a_process_is_stopped_only_with_its_own_start_time() {
    let mut sleeper = Sleeper::new();
    let pid = sleeper.0.id();
    let started = process_started(pid).unwrap();
    assert_eq!(process_started(pid), Some(started));

    // As if the id had been handed to this process after the question was asked.
    for wrong in [started - 1, started + 1] {
        let target = Target::Process {
            pid,
            started: wrong,
        };
        assert_eq!(stop(&target), Err(ControlError::Reused));
        assert!(sleeper.running());
    }

    let target = sleeper.target();
    assert_eq!(stop(&target), Ok(()));
    assert!(!sleeper.running());
    // Already gone, with the id still held by our handle.
    assert_eq!(stop(&target), Ok(()));
}

#[test]
fn only_the_named_process_is_stopped() {
    let mut first = Sleeper::new();
    let mut second = Sleeper::new();
    assert_eq!(stop(&first.target()), Ok(()));
    assert!(!first.running());
    assert!(second.running());
}

#[test]
fn an_id_nobody_has_is_already_stopped() {
    // Ids are multiples of four, so no process can have this one.
    let pid = u32::MAX - 2;
    assert_eq!(process_started(pid), None);
    assert_eq!(stop(&Target::Process { pid, started: 1 }), Ok(()));
}

#[test]
fn a_missing_service_is_reported_and_nothing_else_has_a_start_type() {
    let missing = service(&format!("VkNoSuchService{}", std::process::id()));
    assert_eq!(stop(&missing), Err(ControlError::NotFound));
    assert_eq!(disable(&missing), Err(ControlError::NotFound));
    assert_eq!(make_manual(&missing), Err(ControlError::NotFound));

    let mut sleeper = Sleeper::new();
    let target = sleeper.target();
    let driver = Target::Driver {
        name: "VkNoSuchDriver".into(),
    };
    for other in [&target, &driver] {
        assert_eq!(disable(other), Ok(()));
        assert_eq!(make_manual(other), Ok(()));
    }
    assert!(sleeper.running());
}

#[test]
fn errors_read_as_sentences() {
    assert_eq!(
        ControlError::AccessDenied.to_string(),
        "Access is denied. Run as administrator."
    );
    let names = vec!["Remote Access".into(), "RasMan".into()];
    assert_eq!(
        ControlError::HasDependents(names).to_string(),
        "Other running services depend on it: Remote Access, RasMan. Close them first."
    );
    // ERROR_GEN_FAILURE: Windows' own sentence in the user's language, without the number
    // Rust appends or the last full stop, as `reason` words it.
    let shown = ControlError::Failed(31).to_string();
    let windows = std::io::Error::from_raw_os_error(31).to_string();
    let sentence = windows.strip_suffix(" (os error 31)").unwrap();
    let sentence = sentence.trim_end_matches('.');
    assert!(!sentence.is_empty());
    assert_eq!(shown, sentence);
}

// --- Run in the VM only, against the services check.ps1 creates ---

#[test]
#[ignore = "changes services; run through tests/vm/preflight/check.ps1"]
fn vm_a_service_that_is_starting_or_stopping_is_waited_for() {
    // check.ps1 has just asked the first to start and the second to stop.
    for name in ["VkPreflightStarting", "VkPreflightStopping"] {
        assert_eq!(stop(&service(name)), Ok(()), "{name}");
    }
}

#[test]
#[ignore = "changes services; run through tests/vm/preflight/check.ps1"]
fn vm_stop_and_disable() {
    let target = service("VkPreflightConflict");
    assert_eq!(stop(&target), Ok(()));
    assert_eq!(stop(&target), Ok(()), "already stopped");
    assert_eq!(disable(&target), Ok(()));
}

#[test]
#[ignore = "changes services; run through tests/vm/preflight/check.ps1"]
fn vm_stop_and_make_manual() {
    for name in ["VkPreflightOwner", "VkPreflightDisabled"] {
        assert_eq!(stop(&service(name)), Ok(()), "{name}");
        assert_eq!(make_manual(&service(name)), Ok(()), "{name}");
    }
}

#[test]
#[ignore = "changes services; run through tests/vm/preflight/check.ps1"]
fn vm_dependents_and_a_hang_are_reported() {
    let base = stop(&service("VkPreflightBase"));
    let dependents = vec!["VkPreflightDependent".into()];
    assert_eq!(base, Err(ControlError::HasDependents(dependents)));
    let hung = stop(&service("VkPreflightHang"));
    assert_eq!(hung, Err(ControlError::TimedOut));
}

#[test]
#[ignore = "run through tests/vm/preflight/check.ps1 as an ordinary user"]
fn vm_an_ordinary_user_is_told_why() {
    let target = service("VkPreflightDenied");
    assert_eq!(stop(&target), Err(ControlError::AccessDenied));
    assert_eq!(disable(&target), Err(ControlError::AccessDenied));
    assert_eq!(make_manual(&target), Err(ControlError::AccessDenied));
    let pid = std::env::var("VK_SYSTEM_PID").unwrap().parse().unwrap();
    let process = Target::Process { pid, started: 0 };
    assert_eq!(stop(&process), Err(ControlError::AccessDenied));
}
