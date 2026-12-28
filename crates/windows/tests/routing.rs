//! Drives hosts writes against temporary files. The real hosts file is never opened.
#![cfg(windows)]

use std::fs::{self, OpenOptions};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;

use vk_core::services::Service;
use vk_windows::routing::{HostsError, apply, remove, update};

const DISCORD: [Service; 1] = [Service::Discord];
const TIME: &str = "2026-01-01 00:00";
const USER: &[u8] = b"# mine\r\n10.0.0.1\tnas.local discord.com\r\n10.0.0.2 caf\xe9";
const READONLY: u32 = 0x1;
const HIDDEN: u32 = 0x2;
const SHARE_READ: u32 = 0x1;

/// An empty folder next to the test program, because the system folder may be on another drive.
fn hosts_file(name: &str, content: Option<&[u8]>) -> PathBuf {
    let program = std::env::current_exe().unwrap();
    let folder = program.with_file_name(format!("routing-{name}"));
    fs::create_dir_all(&folder).unwrap();
    for entry in fs::read_dir(&folder).unwrap() {
        let path = entry.unwrap().path();
        attrib(&path, &["-r", "-h"]);
        fs::remove_file(path).unwrap();
    }
    let path = folder.join("hosts");
    if let Some(content) = content {
        fs::write(&path, content).unwrap();
    }
    path
}

fn attrib(path: &Path, flags: &[&str]) {
    let status = Command::new("attrib").args(flags).arg(path).status();
    assert!(status.unwrap().success());
}

fn names(path: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(path.parent().unwrap())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// The access list and owner, as `icacls` prints them.
fn access(path: &Path) -> String {
    let output = Command::new("icacls").arg(path).output().unwrap();
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn apply_and_remove_give_back_the_original_bytes() {
    let path = hosts_file("round", Some(USER));
    let applied = apply(&path, &DISCORD, TIME).unwrap();
    assert!(applied.changed);
    assert_eq!(fs::read(&path).unwrap(), applied.bytes);
    assert_eq!(names(&path), ["hosts", "hosts.VasleshKon.bak"]);

    // Nothing to change means nothing is written.
    let written = fs::metadata(&path).unwrap().last_write_time();
    assert!(!apply(&path, &DISCORD, "2027-01-01 00:00").unwrap().changed);
    assert_eq!(fs::metadata(&path).unwrap().last_write_time(), written);

    remove(&path).unwrap();
    assert_eq!(fs::read(&path).unwrap(), USER);
    // The first backup stays as it was.
    apply(&path, &[Service::Wattpad], TIME).unwrap();
    let backup = path.with_file_name("hosts.VasleshKon.bak");
    assert_eq!(fs::read(backup).unwrap(), USER);
}

#[test]
fn a_missing_file_is_created_and_removal_of_nothing_writes_nothing() {
    let path = hosts_file("missing", None);
    remove(&path).unwrap();
    assert!(!path.exists());
    apply(&path, &DISCORD, TIME).unwrap();
    assert_eq!(names(&path), ["hosts"]);
}

#[test]
fn attributes_and_the_access_list_are_kept() {
    let path = hosts_file("kept", Some(USER));
    // An entry of its own, which a new file in this folder would not inherit.
    let granted = Command::new("icacls")
        .arg(&path)
        .args(["/grant", "*S-1-1-0:(R)"])
        .output()
        .unwrap();
    assert!(granted.status.success());
    attrib(&path, &["+r", "+h"]);
    let before = access(&path);

    apply(&path, &DISCORD, TIME).unwrap();
    let attributes = fs::metadata(&path).unwrap().file_attributes();
    assert_eq!(attributes & (READONLY | HIDDEN), READONLY | HIDDEN);
    assert_eq!(access(&path), before);
}

#[test]
fn a_change_during_the_write_starts_over() {
    let path = hosts_file("changed", Some(b"first\r\n"));
    let mut calls = 0;
    update(&path, |old| {
        calls += 1;
        if calls == 1 {
            fs::write(&path, b"second\r\n").unwrap();
        }
        Ok(([old, b"ours\r\n"].concat(), ()))
    })
    .unwrap();
    assert_eq!(calls, 2);
    assert_eq!(fs::read(&path).unwrap(), b"second\r\nours\r\n");

    let mut calls = 0;
    let result = update(&path, |_| {
        calls += 1;
        fs::write(&path, format!("theirs {calls}")).unwrap();
        Ok((b"ours".to_vec(), ()))
    });
    assert!(matches!(result, Err(HostsError::Changed)), "{result:?}");
    assert_eq!(calls, 3);
    assert_eq!(fs::read(&path).unwrap(), b"theirs 3");
    assert_eq!(names(&path), ["hosts", "hosts.VasleshKon.bak"]);
}

#[test]
fn a_held_file_is_reported_as_blocked_and_left_alone() {
    let path = hosts_file("held", Some(USER));
    attrib(&path, &["+r"]);
    let held = OpenOptions::new()
        .read(true)
        .share_mode(SHARE_READ)
        .open(&path)
        .unwrap();
    let result = apply(&path, &DISCORD, TIME);
    assert!(matches!(result, Err(HostsError::Blocked(_))), "{result:?}");
    drop(held);

    assert_eq!(fs::read(&path).unwrap(), USER);
    let attributes = fs::metadata(&path).unwrap().file_attributes();
    assert_eq!(attributes & READONLY, READONLY);
    assert_eq!(names(&path), ["hosts", "hosts.VasleshKon.bak"]);
}

#[test]
fn a_file_that_is_not_text_is_not_touched() {
    let path = hosts_file("utf16", Some(b"\xff\xfea\0"));
    let result = apply(&path, &DISCORD, TIME);
    assert!(matches!(result, Err(HostsError::NotText)), "{result:?}");
    assert_eq!(names(&path), ["hosts"]);
}

/// Runs a PowerShell line with the file in `$env:HOSTS`.
fn powershell(path: &Path, line: &str) -> String {
    let output = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", line])
        .env("HOSTS", path)
        .env_remove("PSModulePath")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

/// Found on the VM's real hosts file, whose group a new file would not get.
#[test]
fn the_primary_group_is_kept() {
    let path = hosts_file("group", Some(USER));
    // Everyone, which no file gets as its group by itself.
    powershell(
        &path,
        "$a = Get-Acl $env:HOSTS; \
         $a.SetGroup([Security.Principal.SecurityIdentifier]'S-1-1-0'); \
         Set-Acl $env:HOSTS $a",
    );
    let group = "(Get-Acl $env:HOSTS).Group";
    let before = powershell(&path, group);

    apply(&path, &DISCORD, TIME).unwrap();
    assert_eq!(powershell(&path, group), before);
    remove(&path).unwrap();
    assert_eq!(powershell(&path, group), before);
}
