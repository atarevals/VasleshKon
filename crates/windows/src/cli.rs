//! The commands people and scripts run in a console. They wait and set the exit code, which the
//! service program cannot do. What the arguments mean and what is printed is `vk_core::cli`.

use std::cell::RefCell;
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, BufRead, Read, Seek, SeekFrom, Write};
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use serde_json::{Map, Value};
use vk_core::cli::{
    Action, Choice, Invocation, Menu, Tone, configure, conflicts_question, install_note, is_yes,
    last_lines, menu_header, parse, port_question, roblox_line, status_report, tone_of,
};
use vk_core::config::{Dns, Mode, ServiceConfig, resolve_selection};
use vk_core::diagnose::bridge_ready;
use vk_core::install::{Kind, Outcome};
use vk_core::log::TAIL_BYTES;
use vk_core::ports::Observer;
use vk_core::preflight::{Flags, Line, PortOwner, Reply};
use vk_core::services::Service;
use vk_core::status::{Facts, JsonValue, evaluate, status_json};
use vk_windows::desktop::{self, Profiles};
use vk_windows::diagnose::{self, Reach};
use vk_windows::helper::installed_now;
use vk_windows::observe::WindowsObserver;
use vk_windows::profiles::Restart;
use vk_windows::setup::{self, Change, Request, Target, Ui};
use windows_sys::Win32::System::Console::{
    CONSOLE_SCREEN_BUFFER_INFO, CTRL_BREAK_EVENT, CTRL_C_EVENT, FOREGROUND_BLUE, FOREGROUND_GREEN,
    FOREGROUND_INTENSITY, FOREGROUND_RED, GetConsoleScreenBufferInfo, GetStdHandle,
    STD_OUTPUT_HANDLE, SetConsoleCtrlHandler, SetConsoleTextAttribute,
};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

const LOG: &str = "VasleshKon.log";
/// The note reports quote about a failed installation, beside the program.
const NOTE: &str = "VasleshKon-setup.txt";

/// Set by Ctrl+C while a setup runs, which then undoes what it has done.
static CANCELLED: AtomicBool = AtomicBool::new(false);

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect();
    if arguments == ["--voice-watch"] {
        return finish(
            vk_windows::voice::watch_cli()
                .map(|_| ExitCode::SUCCESS)
                .map_err(refused),
        );
    }
    // The setup starts this to change Discord's settings with the desktop user's own rights.
    if let [first, what] = arguments.as_slice()
        && first == desktop::PROFILES
    {
        return desktop::change_profiles(what);
    }
    finish(parse(&arguments).and_then(|invocation| run(&invocation)))
}

fn finish(result: Result<ExitCode, String>) -> ExitCode {
    result.unwrap_or_else(|message| {
        eprintln!("[!] {message}");
        ExitCode::FAILURE
    })
}

/// The error is what to tell the person, and the exit code is then 1.
fn run(invocation: &Invocation) -> Result<ExitCode, String> {
    match invocation.action {
        Action::Status => status(),
        Action::StatusJson => print_status_json(),
        Action::Log => show_log(),
        Action::Test => test_connection(invocation),
        Action::MediaCheck => {
            let passed = diagnose::check_media(|line| {
                say(tone_of(line), line);
            })
            .map_err(|error| vk_windows::reason(&error))?;
            Ok(if passed {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(6)
            })
        }
        Action::UdpCheck => {
            let ok = diagnose::check_udp(|line| {
                say(tone_of(line), line);
            });
            Ok(if ok {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(6)
            })
        }
        Action::VoiceDriver | Action::VoiceQos => {
            let driver = vk_windows::voice::Driver::load().map_err(refused)?;
            driver.check().map_err(refused)?;
            say(
                Tone::Good,
                "WinDivert runtime hashes, filter and in-memory packet test passed.",
            );
            if invocation.action == Action::VoiceDriver {
                return Ok(ExitCode::SUCCESS);
            }
            let path = PathBuf::from(std::env::var_os("APPDATA").ok_or("Missing AppData folder.")?)
                .join(r"discord\logs\discord-webrtc_0");
            let mut log =
                File::open(&path).map_err(|_| "Could not open the Discord desktop voice log.")?;
            log.seek(SeekFrom::End(0)).map_err(refused)?;
            say(
                Tone::Info,
                "Waiting up to 15 seconds for a fresh Discord voice ping.",
            );
            let mut recent = Vec::new();
            let mut target = None;
            for _ in 0..30 {
                thread::sleep(Duration::from_millis(500));
                (&mut log)
                    .take(128 * 1024)
                    .read_to_end(&mut recent)
                    .map_err(refused)?;
                target = String::from_utf8_lossy(&recent)
                    .lines()
                    .rev()
                    .find_map(vk_core::voice::ping_target);
                if target.is_some() {
                    break;
                }
            }
            let peer = target.ok_or("No live Discord voice ping. The driver was not started.")?;
            say(
                Tone::Info,
                "Testing normal packet priority for this Discord voice destination for up to 60 seconds.",
            );
            let changed = driver.trial(peer).map_err(refused)?;
            say(
                Tone::Info,
                &format!(
                    "Trial ended. {changed} high-priority packets changed. Normal routing restored."
                ),
            );
            let mut after = Vec::new();
            log.take(4 * 1024 * 1024)
                .read_to_end(&mut after)
                .map_err(refused)?;
            if let Some(report) = vk_core::diagnose::voice_report(&String::from_utf8_lossy(&after))
            {
                say(Tone::Info, &report);
            }
            Ok(if changed > 0 {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(6)
            })
        }
        Action::VoiceCheck => {
            let path = PathBuf::from(std::env::var_os("APPDATA").ok_or("Missing AppData folder.")?)
                .join(r"discord\logs\discord-webrtc_0");
            let log = tail(&path, 2 * 1024 * 1024)
                .map_err(|_| "Could not read the Discord desktop voice log.")?;
            let mut fallback = vk_core::voice::Fallback::default();
            for line in log.lines() {
                fallback.feed(line);
            }
            say(
                Tone::Info,
                &format!(
                    "Recent screen share attempts: {} connected, {} no route. {} media destinations met the automatic fallback criteria (history only).",
                    fallback.stream_connected,
                    fallback.stream_failures,
                    fallback.targets().len()
                ),
            );
            let report = vk_core::diagnose::voice_report(&log)
                .ok_or("No recent voice probes in the Discord log.")?;
            say(tone_of(&report), &report);
            Ok(ExitCode::SUCCESS)
        }
        Action::UploadCheck => {
            let folder = own_folder()?;
            let reach = Reach::real(
                Dns::Auto,
                folder.clone(),
                folder.join("VasleshKon-setup.txt"),
            )
            .map_err(|error| vk_windows::reason(&error))?;
            let (line, failed) = diagnose::check_uploads(&reach);
            say(tone_of(line), line);
            Ok(if failed {
                ExitCode::from(6)
            } else {
                ExitCode::SUCCESS
            })
        }
        Action::Install => install(invocation),
        Action::Uninstall => uninstall(),
        Action::Start => change(Change::Start(invocation.flags), invocation),
        Action::Stop => change(Change::Stop, invocation),
        Action::CfDns => change(Change::SystemDns { cloudflare: true }, invocation),
        Action::ResetDns => change(Change::SystemDns { cloudflare: false }, invocation),
        Action::ClearLog => clear_log(),
        Action::FixDiscord => fix_discord(),
        Action::Menu => menu(),
    }
}

/// One line of UTF-8, colored in a console. `false` when nothing reads it any more.
fn say(tone: Tone, line: &str) -> bool {
    let color = match tone {
        Tone::Good => Some(FOREGROUND_GREEN),
        Tone::Info => Some(FOREGROUND_RED | FOREGROUND_GREEN),
        Tone::Bad => Some(FOREGROUND_RED),
        Tone::Heading => Some(FOREGROUND_GREEN | FOREGROUND_BLUE),
        Tone::Plain => None,
    };
    // SAFETY: no pointers are passed, and the structure is plain data that the call fills.
    let (console, mut screen) = unsafe {
        (
            GetStdHandle(STD_OUTPUT_HANDLE),
            std::mem::zeroed::<CONSOLE_SCREEN_BUFFER_INFO>(),
        )
    };
    // Fails when the output is a file or a pipe, which get no color.
    // SAFETY: the pointer is valid for the call.
    let color = color.filter(|_| unsafe { GetConsoleScreenBufferInfo(console, &mut screen) } != 0);
    let paint = |attributes| {
        // SAFETY: the handle was just accepted as a console.
        unsafe { SetConsoleTextAttribute(console, attributes) };
    };
    if let Some(color) = color {
        paint((screen.wAttributes & 0xF0) | color | FOREGROUND_INTENSITY);
    }
    let mut output = io::stdout().lock();
    let written = write!(output, "{line}\r\n").and_then(|()| output.flush());
    if color.is_some() {
        paint(screen.wAttributes);
    }
    written.is_ok()
}

/// The answer to a question, or `None` when there is no more input.
fn read_line(question: &str) -> Option<String> {
    let mut output = io::stdout().lock();
    write!(output, "{question}: ")
        .and_then(|()| output.flush())
        .ok()?;
    let mut answer = String::new();
    let read = io::stdin().lock().read_line(&mut answer).ok()?;
    if read == 0 {
        // Ctrl+C ends the read a moment before its handler runs.
        thread::sleep(Duration::from_millis(100));
        return None;
    }
    Some(answer.trim_end_matches(['\r', '\n']).into())
}

fn observer() -> Result<WindowsObserver, String> {
    WindowsObserver::from_env().map_err(|error| error.to_string())
}

fn fields(observer: &WindowsObserver) -> Result<[(&'static str, JsonValue); 17], String> {
    status_json(&observer.observe()).map_err(|_| "Some system details could not be read.".into())
}

fn status() -> Result<ExitCode, String> {
    for (tone, line) in status_report(&fields(&observer()?)?) {
        say(tone, &line);
    }
    Ok(ExitCode::SUCCESS)
}

/// One line of JSON with the field names and types that scripts already read.
fn print_status_json() -> Result<ExitCode, String> {
    let fields: Map<String, Value> = fields(&observer()?)?
        .into_iter()
        .map(|(name, value)| {
            let value = match value {
                JsonValue::Bool(value) => value.into(),
                JsonValue::Text(value) => value.into(),
                JsonValue::List(values) => values.into(),
            };
            (name.to_owned(), value)
        })
        .collect();
    say(Tone::Plain, &Value::Object(fields).to_string());
    Ok(ExitCode::SUCCESS)
}

/// The folder this program runs from, where a copy that is not installed keeps its files.
fn own_folder() -> Result<PathBuf, String> {
    let program = std::env::current_exe().map_err(|error| vk_windows::reason(&error))?;
    let folder = program.parent().ok_or("The program has no folder.")?;
    Ok(folder.to_owned())
}

/// The installed service writes beside itself, as the script's `$DataDir` follows.
fn data_folder(observer: &WindowsObserver) -> Result<PathBuf, String> {
    let installed = observer
        .install_dir
        .join("VasleshKon-service.exe")
        .is_file();
    match installed {
        true => Ok(observer.install_dir.join("Data")),
        false => own_folder(),
    }
}

fn show_log() -> Result<ExitCode, String> {
    let path = data_folder(&observer()?)?.join(LOG);
    let text = match tail(&path, TAIL_BYTES as u64) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            say(Tone::Info, "[i] No entries yet.");
            return Ok(ExitCode::SUCCESS);
        }
        Err(error) => return Err(vk_windows::reason(&error)),
    };
    for line in last_lines(&text, 40) {
        say(tone_of(line), line);
    }
    Ok(ExitCode::SUCCESS)
}

/// The end of a file, which holds far more than the lines shown.
fn tail(path: &Path, limit: u64) -> io::Result<String> {
    let mut file = File::open(path)?;
    let length = file.metadata()?.len();
    file.seek(SeekFrom::Start(length.saturating_sub(limit)))?;
    let mut bytes = Vec::new();
    file.take(limit).read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Exits with 0 when every service passed and 6 when one did not.
fn test_connection(invocation: &Invocation) -> Result<ExitCode, String> {
    let observer = observer()?;
    let installed = evaluate(&observer.observe()).services;
    let services =
        resolve_selection(&invocation.services, &installed).map_err(|error| error.to_string())?;
    let services = if invocation.services.is_empty() {
        Service::connected(&services)
    } else {
        services
    };
    let note = own_folder()?.join("VasleshKon-setup.txt");
    let reach = Reach::real(
        invocation.dns.unwrap_or(Dns::Auto),
        data_folder(&observer)?,
        note,
    )
    .map_err(|error| vk_windows::reason(&error))?;
    let print = |line: &str| say(tone_of(line), line);
    let code = diagnose::run(&reach, diagnose::setup(services), print);
    Ok(code.map_or(ExitCode::FAILURE, ExitCode::from))
}

/// Prints what a setup says and asks its questions in this console.
#[derive(Default)]
struct Console {
    /// The last `[!]` line, which the install note quotes.
    problem: RefCell<String>,
}

impl Ui for Console {
    fn heading(&self, text: &str) {
        say(Tone::Heading, &format!("# {text}"));
    }

    fn line(&self, line: &Line) {
        match line {
            Line::Ok(text) => say(Tone::Good, &format!("[+] {text}")),
            Line::Info(text) => say(Tone::Info, &format!("[i] {text}")),
            Line::Bad(text) => {
                *self.problem.borrow_mut() = text.clone();
                say(Tone::Bad, &format!("[!] {text}"))
            }
        };
    }

    fn ask_conflicts(&self, _names: Vec<String>) -> Reply {
        let yes = read_line(conflicts_question()).is_some_and(|answer| is_yes(&answer));
        match yes {
            true => Reply::StopConflicts,
            false if self.is_cancelled() => Reply::Cancel,
            false => Reply::KeepConflicts,
        }
    }

    fn ask_port(&self, owner: &PortOwner) -> Reply {
        Reply::Port(read_line(port_question(owner)).is_some_and(|answer| is_yes(&answer)))
    }

    fn is_cancelled(&self) -> bool {
        CANCELLED.load(Ordering::Relaxed)
    }
}

unsafe extern "system" fn on_control(event: u32) -> i32 {
    let cancel = matches!(event, CTRL_C_EVENT | CTRL_BREAK_EVENT);
    if cancel {
        CANCELLED.store(true, Ordering::Relaxed);
    }
    cancel.into()
}

/// Runs a setup with Ctrl+C asking it to stop, instead of ending the program halfway.
fn cancellable<T>(work: impl FnOnce() -> T) -> T {
    CANCELLED.store(false, Ordering::Relaxed);
    // SAFETY: the handler only stores a flag and lives as long as the program.
    unsafe { SetConsoleCtrlHandler(Some(on_control), 1) };
    let result = work();
    // SAFETY: removes the handler added above.
    unsafe { SetConsoleCtrlHandler(Some(on_control), 0) };
    result
}

fn refused(error: io::Error) -> String {
    vk_windows::reason(&error)
}

/// The only way to anything that changes the machine. It refuses without administrator rights.
fn target() -> Result<Target, String> {
    Target::real().map_err(refused)
}

fn request(kind: Kind, config: ServiceConfig, flags: Flags) -> Result<Request, String> {
    Ok(Request {
        kind,
        config,
        flags,
        user: desktop::desktop_user().map_err(refused)?,
        installed: installed_now(),
        change_profiles: true,
    })
}

fn carry_out(target: Target, request: Request, console: &Console) -> Result<Outcome, String> {
    cancellable(|| setup::carry_out(target, request, console, &mut |_, _| {})).map_err(refused)
}

fn install(invocation: &Invocation) -> Result<ExitCode, String> {
    let target = target()?;
    let facts = observer()?.observe();
    let services = resolve_selection(&invocation.services, &evaluate(&facts).services)
        .map_err(|error| error.to_string())?;
    // Settings that cannot be read must not be replaced by the defaults.
    let saved = facts
        .config
        .map_err(|_| "Some system details could not be read.".to_owned())?;
    let (config, notes) = configure(invocation, services.clone(), saved.as_deref().unwrap_or(""));
    let console = Console::default();
    notes.iter().for_each(|note| console.line(note));

    let request = request(Kind::Install, config, invocation.flags)?;
    let outcome = carry_out(target, request, &console)?;
    keep_note(install_note(&outcome, &console.problem.borrow()));
    if matches!(outcome, Outcome::Done { .. }) {
        start_media_watch(&services);
        if invocation.mode != Mode::Auto {
            console.line(&Line::Info(format!(
                "Manual method: {}. Switch back to Automatic if you have trouble connecting.",
                invocation.mode.name()
            )));
        }
        restart_apps(&console, &services, invocation)?;
    }
    Ok(ExitCode::from(outcome.exit_code()))
}

/// A note that cannot be written is not worth failing the setup for.
fn keep_note(note: Option<String>) {
    let (Some(note), Ok(folder)) = (note, own_folder()) else {
        return;
    };
    let path = folder.join(NOTE);
    let _ = match note.is_empty() {
        true => fs::remove_file(path),
        false => fs::write(path, format!("{} · {note}", installed_now())),
    };
}

/// `-NoAppRestart` leaves the apps alone.
fn restart_apps(
    console: &Console,
    services: &[Service],
    invocation: &Invocation,
) -> Result<(), String> {
    if invocation.no_app_restart {
        return Ok(());
    }
    if services.contains(&Service::Discord) {
        discord(console, Profiles::Restart);
    }
    if services.contains(&Service::Roblox) {
        let processes = observer()?.observe().processes.unwrap_or_default();
        let names: Vec<&str> = processes
            .iter()
            .map(|process| process.name.as_str())
            .collect();
        console.line(&roblox_line(&names));
    }
    Ok(())
}

/// Changes or restarts Discord through a child with the desktop user's own rights. `None` when
/// that did not happen, which is then said. Otherwise, whether the child had a line to print.
fn discord(console: &Console, what: Profiles) -> Option<bool> {
    // Only a change of settings can go unsaid, a restart names its own failure.
    let failed = match what {
        Profiles::Restart => "",
        _ => "Discord was not updated: ",
    };
    let changed = std::env::current_exe()
        .and_then(|program| desktop::change_profiles_as_user(&program, what));
    match changed {
        Ok(None) => return Some(false),
        Ok(Some(line)) if Some(&line) == Restart::Reopened.message().as_ref() => {
            console.line(&Line::Ok(line));
        }
        Ok(Some(line)) => console.line(&Line::Info(line)),
        Err(error) => {
            let why = vk_windows::reason(&error);
            console.line(&Line::Info(format!("{failed}{why}")));
            return None;
        }
    }
    Some(true)
}

fn uninstall() -> Result<ExitCode, String> {
    let target = target()?;
    let console = Console::default();
    console.heading("Uninstalling");
    let request = request(Kind::Remove, ServiceConfig::default(), Flags::default())?;
    let outcome = carry_out(target, request, &console)?;
    if matches!(outcome, Outcome::Done { .. }) {
        // What a copy that was never installed left beside itself.
        let folder = own_folder()?;
        for name in [
            "VasleshKon-report.txt",
            "VasleshKon-strategy.txt",
            "VasleshKon-dns.txt",
        ] {
            let _ = fs::remove_file(folder.join(name));
        }
    }
    Ok(ExitCode::from(outcome.exit_code()))
}

/// Start, stop and the system DNS, as the window's helper does them.
fn start_media_watch(services: &[Service]) {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    if !services.contains(&Service::Discord) {
        return;
    }
    if let Err(e) = std::env::current_exe().and_then(|exe| {
        Command::new(exe)
            .arg("--voice-watch")
            .creation_flags(0x08000000)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
    }) {
        say(Tone::Bad, &format!("Discord fallback unavailable: {e}"));
    }
}

fn change(change: Change, invocation: &Invocation) -> Result<ExitCode, String> {
    let target = target()?;
    let console = Console::default();
    if let Err(trouble) = cancellable(|| setup::change(target, change, &console)) {
        return Ok(ExitCode::from(trouble.exit_code()));
    }
    match change {
        Change::Start(_) => {
            let facts: Facts = observer()?.observe();
            let services = evaluate(&facts).services;
            start_media_watch(&services);
            if services.contains(&Service::Discord) {
                let bridge = match bridge_ready(&facts) {
                    true => Profiles::BridgeOn,
                    false => Profiles::BridgeOff,
                };
                discord(&console, bridge);
            }
            restart_apps(&console, &services, invocation)?;
        }
        Change::Stop => {
            discord(&console, Profiles::Clear);
        }
        Change::SystemDns { .. } => {}
    }
    Ok(ExitCode::SUCCESS)
}

fn clear_log() -> Result<ExitCode, String> {
    target()?;
    setup::empty_file(&data_folder(&observer()?)?.join(LOG)).map_err(refused)?;
    say(Tone::Good, "[+] Log cleared.");
    Ok(ExitCode::SUCCESS)
}

fn fix_discord() -> Result<ExitCode, String> {
    target()?;
    say(Tone::Heading, "# Repair Discord");
    let observer = observer()?;
    let facts = observer.observe();
    let ready = fields(&observer)?
        .iter()
        .any(|(name, value)| *name == "proxy" && *value == JsonValue::Bool(true));
    if !ready || !evaluate(&facts).services.contains(&Service::Discord) {
        return Err("Install and start VasleshKon with Discord selected.".into());
    }
    if !bridge_ready(&facts) {
        return Err("The update bridge is off. Enable it in Settings and click Apply.".into());
    }
    let console = Console::default();
    match discord(&console, Profiles::Repair) {
        None => return Ok(ExitCode::FAILURE),
        // A repair only has something to say when there is no Discord to repair.
        Some(true) => {
            console.line(&Line::Info("If setup fails, run this repair again.".into()));
            return Ok(ExitCode::SUCCESS);
        }
        Some(false) => {}
    }
    console.line(&Line::Ok(
        "Connected Discord to the local update bridge.".into(),
    ));
    discord(&console, Profiles::Restart);
    Ok(ExitCode::SUCCESS)
}

/// Asks Windows for administrator rights with its own prompt, and starts the menu again in the
/// same folder. Declining changes nothing.
fn elevate(program: &Path) -> Result<ExitCode, String> {
    say(Tone::Plain, "Requesting administrator access...");
    let wide = |text: &OsStr| -> Vec<u16> { text.encode_wide().chain([0]).collect() };
    let verb = wide("runas".as_ref());
    let file = wide(program.as_os_str());
    let arguments = wide("console".as_ref());
    let folder = std::env::current_dir().map_err(refused)?;
    let folder = wide(folder.as_os_str());
    // SAFETY: every string is NUL terminated and outlives the call, the window may be null.
    let result = unsafe {
        ShellExecuteW(
            null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            arguments.as_ptr(),
            folder.as_ptr(),
            SW_SHOWNORMAL,
        )
    };
    // Up to 32 is an error code, anything above is success.
    match result as usize > 32 {
        true => Ok(ExitCode::SUCCESS),
        false => Err(refused(io::Error::last_os_error())),
    }
}

/// The numbered menu of `VasleshKon.bat console`. Each choice is a command of its own.
fn menu() -> Result<ExitCode, String> {
    let program = std::env::current_exe().map_err(refused)?;
    // Only the shipped program asks for more rights. A copy under another name cannot set up.
    let shipped = program
        .file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case("vasleshkon-cli.exe"));
    if shipped && !setup::is_elevated().map_err(refused)? {
        return elevate(&program);
    }
    let mut current = Menu::Main;
    loop {
        if current == Menu::Main {
            say(Tone::Plain, &menu_header(env!("CARGO_PKG_VERSION")));
            say(Tone::Plain, "");
            let _ = finish(status());
        }
        say(Tone::Plain, "");
        say(Tone::Plain, current.text());
        say(Tone::Plain, "");
        let Some(answer) = read_line("Your choice") else {
            return Ok(ExitCode::SUCCESS);
        };
        current = match current.choose(&answer) {
            Choice::Show(next) => next,
            Choice::Exit => return Ok(ExitCode::SUCCESS),
            Choice::Run(invocation) => {
                let _ = finish(run(&invocation));
                if read_line("Press Enter to continue").is_none() {
                    return Ok(ExitCode::SUCCESS);
                }
                Menu::Main
            }
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // A link needs administrator rights to make, so tests\vm\cli\check.ps1 covers the refusal.
    #[test]
    fn clearing_empties_the_log_and_a_missing_one_is_fine() {
        let log = std::env::current_exe()
            .unwrap()
            .with_file_name("cli-clear.log");
        fs::write(
            &log,
            "12:00:00 [+] x
",
        )
        .unwrap();
        setup::empty_file(&log).unwrap();
        assert_eq!(fs::metadata(&log).unwrap().len(), 0);
        fs::remove_file(&log).unwrap();
        setup::empty_file(&log).unwrap();
        assert!(!log.exists());
    }
}
