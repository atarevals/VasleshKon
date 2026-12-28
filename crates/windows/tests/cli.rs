//! Runs the console program. Only commands that read appear here: one that changes the machine
//! must never run on a build host.

#![cfg(windows)]

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

/// Not the shipped name, so the copy refuses every change and never asks for administrator rights,
/// whoever runs the tests.
const UNDER_TEST: &str = "cli-under-test.exe";

/// A copy of the program in a folder of its own, on a machine where nothing is installed there.
struct Program {
    folder: PathBuf,
}

impl Program {
    fn new(name: &str) -> Self {
        let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("cli-{name}"));
        fs::create_dir_all(folder.join("programs")).unwrap();
        let _ = fs::remove_file(folder.join("VasleshKon.log"));
        fs::copy(
            env!("CARGO_BIN_EXE_vasleshkon-cli"),
            folder.join(UNDER_TEST),
        )
        .unwrap();
        Self { folder }
    }

    fn run(&self, arguments: &[&str]) -> Output {
        self.typing(arguments, "")
    }

    /// `input` is what a person types, followed by the end of input.
    fn typing(&self, arguments: &[&str], input: &str) -> Output {
        let mut child = Command::new(self.folder.join(UNDER_TEST))
            .args(arguments)
            // No installed copy is found here, so the files beside the program are used.
            .env("ProgramFiles", self.folder.join("programs"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(input.as_bytes()).unwrap();
        drop(stdin);
        child.wait_with_output().unwrap()
    }
}

fn text(bytes: &[u8]) -> &str {
    std::str::from_utf8(bytes).unwrap()
}

#[test]
fn a_bad_argument_says_what_is_wrong_and_exits_with_1() {
    let program = Program::new("bad");
    for arguments in [&["bogus"][..], &["status", "-Nope"], &["-Mode", "fast"]] {
        let output = program.run(arguments);
        assert_eq!(output.status.code(), Some(1), "{arguments:?}");
        assert!(output.stdout.is_empty(), "{arguments:?}");
        assert!(text(&output.stderr).starts_with("[!] "), "{arguments:?}");
    }
}

#[test]
fn an_empty_log_says_so() {
    let output = Program::new("empty").run(&["log"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(text(&output.stdout), "[i] No entries yet.\r\n");
}

#[test]
fn the_log_prints_its_last_40_lines_in_utf_8() {
    let program = Program::new("log");
    let lines: Vec<String> = (1..=50)
        .map(|i| format!("12:00:00 [+] línea {i}"))
        .collect();
    fs::write(
        program.folder.join("VasleshKon.log"),
        lines.join("\r\n") + "\r\n",
    )
    .unwrap();
    let output = program.run(&["-Action", "LOG"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(text(&output.stdout), lines[10..].join("\r\n") + "\r\n");
}

#[test]
fn status_is_the_default_and_prints_its_rows() {
    let program = Program::new("status");
    let output = program.run(&[]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let printed = text(&output.stdout);
    for row in [
        "  Services                 : ",
        "  Proxy                    : ",
        "  Routing (hosts)          : ",
        "  Cloudflare DNS rule      : ",
        "  System DNS (Cloudflare)  : ",
        "  Start automatically      : OFF",
    ] {
        assert!(printed.contains(row), "{row:?} in {printed}");
    }
}

#[test]
fn statusjson_is_one_line() {
    let output = Program::new("json").run(&["statusjson"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let printed = text(&output.stdout);
    assert!(
        printed.starts_with('{') && printed.ends_with("}\r\n"),
        "{printed}"
    );
    assert_eq!(printed.lines().count(), 1);
}

#[test]
fn every_change_is_refused_before_it_starts() {
    let program = Program::new("refused");
    let log = program.folder.join("VasleshKon.log");
    fs::write(&log, "kept\r\n").unwrap();
    for action in [
        "install",
        "uninstall",
        "start",
        "stop",
        "cfdns",
        "resetdns",
        "clearlog",
        "fixdiscord",
    ] {
        let output = program.run(&[action, "-NoPrompt"]);
        assert_eq!(output.status.code(), Some(1), "{action}");
        assert_eq!(text(&output.stdout), "", "{action}");
        assert_eq!(
            text(&output.stderr).trim(),
            "[!] Only a VasleshKon program can run the setup.",
            "{action}"
        );
    }
    assert_eq!(fs::read_to_string(log).unwrap(), "kept\r\n");
}

#[test]
fn the_menu_shows_the_state_and_leaves_on_0_or_at_the_end_of_input() {
    let program = Program::new("menu");
    for input in ["0\n", ""] {
        let output = program.typing(&["console"], input);
        assert_eq!(output.status.code(), Some(0), "{input:?}");
        let printed = text(&output.stdout);
        assert!(printed.contains("VasleshKon v"), "{printed}");
        assert!(
            printed.contains("  Proxy                    : "),
            "{printed}"
        );
        assert!(printed.contains("  [9] Cloudflare DNS"), "{printed}");
        assert!(printed.ends_with("Your choice: "), "{printed}");
    }
}

#[test]
fn a_menu_choice_runs_and_returns_to_the_menu() {
    // Services, Back, then Stop, which this copy refuses, then Exit.
    let output = Program::new("choice").typing(&["console"], "8\n0\n4\n\n0\n");
    assert_eq!(output.status.code(), Some(0));
    let printed = text(&output.stdout);
    assert!(
        printed.contains("Which services should use VasleshKon?"),
        "{printed}"
    );
    assert!(printed.contains("Press Enter to continue: "), "{printed}");
    assert_eq!(
        printed.matches("  [1] Install / Repair").count(),
        3,
        "{printed}"
    );
    assert!(text(&output.stderr).contains("Only a VasleshKon program"));
}
