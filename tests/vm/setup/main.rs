//! Runs the real setup in a disposable VM and dies where it is told to. Never shipped.
//!
//! `setup-test steps <install|remove>` lists the steps as JSON.
//! `setup-test run <install|remove> --installed <date> [--die <step>:<before|after|torn>]`
//! `setup-test resume --installed <date>` only finishes an interrupted setup.
//!
//! A step is a name from `steps`, or one of `begin`, `committed`, `undoing` and `closed` for the
//! other journal lines. `undo-` before a step means the moment it is undone.
//!
//! Exit codes: the product's, 99 for the planned death, 98 if the chosen step was never reached,
//! 97 for wrong arguments and 96 if the setup could not even be tried.
//! `Target::real` lets this program through only inside Windows Sandbox.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

use serde_json::json;
use vk_core::config::ServiceConfig;
use vk_core::install::{Action, Check, Kind, Outcome, Step};
use vk_core::preflight::{Flags, Line, PortOwner, Reply};
use vk_windows::desktop::desktop_user;
use vk_windows::setup::{Moment, Request, Target, Ui, carry_out, journal_path, resume};

const DIED: u32 = 99;
const NOT_REACHED: u8 = 98;
const USAGE: u8 = 97;
const NOT_TRIED: u8 = 96;

/// Prints everything and refuses every question.
struct Console;

impl Ui for Console {
    fn heading(&self, text: &str) {
        println!("# {text}");
    }
    fn line(&self, line: &Line) {
        match line {
            Line::Ok(text) => println!("[+] {text}"),
            Line::Info(text) => println!("[i] {text}"),
            Line::Bad(text) => println!("[!] {text}"),
        }
    }
    fn ask_conflicts(&self, names: Vec<String>) -> Reply {
        println!("[!] Refused: {}", names.join(", "));
        Reply::Cancel
    }
    fn ask_port(&self, owner: &PortOwner) -> Reply {
        println!("[!] Refused: {}", owner.label);
        Reply::Port(false)
    }
    fn is_cancelled(&self) -> bool {
        false
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Point {
    Before,
    After,
    /// Half of the journal line reaches the disk.
    Torn,
}

struct Death {
    step: String,
    point: Point,
}

fn parse_death(text: &str) -> Option<Death> {
    let (step, point) = text.split_once(':')?;
    let point = match point {
        "before" => Point::Before,
        "after" => Point::After,
        "torn" => Point::Torn,
        _ => return None,
    };
    Some(Death {
        step: step.into(),
        point,
    })
}

/// The name of an action, and its journal line if it writes one.
fn name(action: &Action) -> (String, Option<&str>) {
    let plain = |name: &str| (name.to_owned(), None);
    match action {
        Action::Check(Check::Preflight) => plain("check-preflight"),
        Action::Check(Check::Owner) => plain("check-owner"),
        Action::Begin(_) => plain("begin"),
        Action::Append(line) => {
            let text = line.trim_start().trim_end_matches(';');
            (text.trim_start_matches("step ").into(), Some(line))
        }
        Action::Do(step) => plain(step.name()),
        Action::Undo(step) => (format!("undo-{}", step.name()), None),
        Action::Discard => plain("discard"),
        Action::Finish(_) => plain("finish"),
    }
}

/// Ends this process at once. No destructor runs and nothing is flushed.
fn die() -> ! {
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
    // SAFETY: the pseudo handle is always valid.
    unsafe { TerminateProcess(GetCurrentProcess(), DIED) };
    std::process::abort()
}

fn watch(death: Option<&Death>, journal: &Path, moment: Moment, action: &Action) {
    let Some(death) = death else { return };
    let (name, line) = name(action);
    if name != death.step {
        return;
    }
    // A step's journal line comes first and the step itself next. "Before" and "after" mean the
    // step, except for lines that announce none.
    let announces = line.is_some_and(|line| line.trim_start().starts_with("step "));
    match (death.point, moment) {
        (Point::Torn, Moment::Before) => {
            let Some(line) = line else { return };
            let half = &line.as_bytes()[..line.len() / 2];
            let file = OpenOptions::new().append(true).open(journal);
            let written = file.and_then(|mut file| {
                file.write_all(half)?;
                file.sync_all()
            });
            // Otherwise the run goes on and ends with "never reached".
            if written.is_ok() {
                die();
            }
        }
        (Point::Before, Moment::Before) | (Point::After, Moment::After) if !announces => die(),
        _ => {}
    }
}

fn request(kind: Kind, installed: &str) -> std::io::Result<Request> {
    Ok(Request {
        kind,
        config: ServiceConfig::default(),
        flags: Flags {
            no_prompt: true,
            ..Flags::default()
        },
        user: desktop_user()?,
        installed: installed.into(),
        change_profiles: true,
    })
}

fn parse_kind(name: &str) -> Option<Kind> {
    match name {
        "install" => Some(Kind::Install),
        "remove" => Some(Kind::Remove),
        _ => None,
    }
}

fn print_steps(kind: Kind) {
    let (first, second) = kind.plan();
    let entry = |step: &Step, committed| json!({ "step": step.name(), "committed": committed });
    let steps: Vec<_> = first
        .iter()
        .map(|step| entry(step, false))
        .chain(second.iter().map(|step| entry(step, true)))
        .collect();
    println!("{}", json!(steps));
}

/// `None` for `kind` only finishes what is open.
fn try_setup(
    kind: Option<Kind>,
    installed: &str,
    death: Option<&Death>,
) -> std::io::Result<Option<Outcome>> {
    let target = Target::real()?;
    let journal = journal_path(&target);
    let request = request(kind.unwrap_or(Kind::Install), installed)?;
    let mut hook = |moment: Moment<'_>, action: &Action| watch(death, &journal, moment, action);
    match kind {
        Some(_) => carry_out(target, request, &Console, &mut hook).map(Some),
        None => resume(target, request, &Console, &mut hook),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let usage = ExitCode::from(USAGE);
    let (kind, installed, death) = match args.as_slice() {
        ["steps", name] => {
            let Some(kind) = parse_kind(name) else {
                return usage;
            };
            print_steps(kind);
            return ExitCode::SUCCESS;
        }
        ["resume", "--installed", installed] => (None, *installed, None),
        ["run", name, "--installed", installed, rest @ ..] => {
            let Some(kind) = parse_kind(name) else {
                return usage;
            };
            let death = match rest {
                [] => None,
                ["--die", death] => match parse_death(death) {
                    Some(death) => Some(death),
                    None => return usage,
                },
                _ => return usage,
            };
            (Some(kind), *installed, death)
        }
        _ => return usage,
    };
    match try_setup(kind, installed, death.as_ref()) {
        Err(error) => {
            println!("[!] {}", vk_windows::reason(&error));
            ExitCode::from(NOT_TRIED)
        }
        // Still alive, although it should have died.
        Ok(_) if death.is_some() => ExitCode::from(NOT_REACHED),
        Ok(outcome) => ExitCode::from(outcome.map_or(0, |outcome| outcome.exit_code())),
    }
}
