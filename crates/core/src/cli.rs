//! The command line of the original script, its actions and switches, as a typed request.
//! Names and values ignore case and an option may be shortened, as PowerShell binds them.

use crate::config::{Dns, LogLevel, Mode, ServiceConfig};
use crate::install::{Cause, Outcome, Refusal};
use crate::preflight::{Flags, Line, PortOwner};
use crate::services::Service;
use crate::status::JsonValue;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Action {
    Install,
    Uninstall,
    Start,
    Stop,
    #[default]
    Status,
    StatusJson,
    Test,
    UploadCheck,
    MediaCheck,
    VoiceCheck,
    UdpCheck,
    VoiceQos,
    VoiceDriver,
    Log,
    ClearLog,
    FixDiscord,
    CfDns,
    ResetDns,
    /// The numbered menu of `VasleshKon.bat console`.
    Menu,
}

const ACTIONS: [(&str, Action); 19] = [
    ("install", Action::Install),
    ("uninstall", Action::Uninstall),
    ("start", Action::Start),
    ("stop", Action::Stop),
    ("status", Action::Status),
    ("statusjson", Action::StatusJson),
    ("test", Action::Test),
    ("upload-check", Action::UploadCheck),
    ("media-check", Action::MediaCheck),
    ("voice-check", Action::VoiceCheck),
    ("udp-check", Action::UdpCheck),
    ("voice-qos", Action::VoiceQos),
    ("voice-driver", Action::VoiceDriver),
    ("log", Action::Log),
    ("clearlog", Action::ClearLog),
    ("fixdiscord", Action::FixDiscord),
    ("cfdns", Action::CfDns),
    ("resetdns", Action::ResetDns),
    ("console", Action::Menu),
];

/// The first `VALUED` take a value, and arguments without a name fill them in this order.
const OPTIONS: [&str; 12] = [
    "Action",
    "Mode",
    "Services",
    "Dns",
    "Bridge",
    "Tray",
    "LogLevel",
    "NoAppRestart",
    "NoPrompt",
    "StopConflicts",
    "FreePort",
    // Setup never changes the system DNS, so this one is accepted and means nothing.
    "SkipSystemDns",
];
const VALUED: usize = 7;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invocation {
    pub action: Action,
    pub mode: Mode,
    /// As typed. `config::resolve_selection` reads it against what is installed.
    pub services: String,
    /// `None` keeps the saved choice, and so do the next three.
    pub dns: Option<Dns>,
    pub bridge: Option<bool>,
    pub tray: Option<bool>,
    pub log: Option<LogLevel>,
    pub flags: Flags,
    pub no_app_restart: bool,
}

impl Default for Invocation {
    fn default() -> Self {
        Self {
            action: Action::Status,
            mode: Mode::Auto,
            services: String::new(),
            dns: None,
            bridge: None,
            tray: None,
            log: None,
            flags: Flags::default(),
            no_app_restart: false,
        }
    }
}

/// The error is the line to show. Unlike the script, an unknown option or a spare argument is
/// refused instead of ignored, so a typing mistake changes nothing.
pub fn parse<S: AsRef<str>>(arguments: &[S]) -> Result<Invocation, String> {
    let mut values: [Option<&str>; VALUED] = [None; VALUED];
    let mut switches = [false; OPTIONS.len() - VALUED];
    let mut unnamed = Vec::new();
    let mut arguments = arguments.iter().map(AsRef::as_ref).peekable();
    while let Some(argument) = arguments.next() {
        let Some(option) = argument.strip_prefix('-') else {
            unnamed.push(argument);
            continue;
        };
        let (name, attached) = match option.split_once(':') {
            Some((name, value)) => (name, Some(value)),
            None => (option, None),
        };
        let index = find_option(name).ok_or_else(|| format!("Unknown option: {argument}."))?;
        let again = if index < VALUED {
            let value = attached
                .or_else(|| arguments.next_if(|next| !next.starts_with('-')))
                .ok_or_else(|| format!("-{} needs a value.", OPTIONS[index]))?;
            values[index].replace(value).is_some()
        } else if attached.is_some() {
            return Err(format!("-{} takes no value.", OPTIONS[index]));
        } else {
            std::mem::replace(&mut switches[index - VALUED], true)
        };
        if again {
            return Err(format!("-{} is given twice.", OPTIONS[index]));
        }
    }

    let mut unnamed = unnamed.into_iter();
    for value in values.iter_mut().filter(|value| value.is_none()) {
        *value = unnamed.next();
    }
    if let Some(spare) = unnamed.next() {
        return Err(format!("Unexpected argument: {spare}."));
    }

    let [action, mode, services, dns, bridge, tray, log] = values;
    let on_off = [("on", true), ("off", false)];
    let [
        no_app_restart,
        no_prompt,
        stop_conflicts,
        free_port,
        _skip_system_dns,
    ] = switches;
    Ok(Invocation {
        action: choose("Action", action, &ACTIONS)?.unwrap_or_default(),
        mode: choose("Mode", mode, &named(Mode::ALL, Mode::name))?.unwrap_or(Mode::Auto),
        services: services.unwrap_or_default().into(),
        dns: saved_or("Dns", dns, &named(Dns::ALL, Dns::name))?,
        bridge: saved_or("Bridge", bridge, &on_off)?,
        tray: saved_or("Tray", tray, &on_off)?,
        log: saved_or("LogLevel", log, &named(LogLevel::ALL, LogLevel::name))?,
        flags: Flags {
            no_prompt,
            stop_conflicts,
            free_port,
        },
        no_app_restart,
    })
}

/// The option with this name, or the only one that begins with it.
fn find_option(name: &str) -> Option<usize> {
    let begins = |option: &str| {
        option
            .get(..name.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(name))
    };
    let mut matches = (0..OPTIONS.len()).filter(|&i| !name.is_empty() && begins(OPTIONS[i]));
    let first = matches.next()?;
    let exact = OPTIONS[first].len() == name.len();
    (exact || matches.next().is_none()).then_some(first)
}

fn named<T: Copy>(all: &[T], name: fn(T) -> &'static str) -> Vec<(&'static str, T)> {
    all.iter().map(|&choice| (name(choice), choice)).collect()
}

fn choose<T: Copy>(
    option: &str,
    value: Option<&str>,
    choices: &[(&str, T)],
) -> Result<Option<T>, String> {
    let Some(value) = value else {
        return Ok(None);
    };
    let found = choices
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(value));
    let Some(&(_, choice)) = found else {
        let names: Vec<&str> = choices.iter().map(|&(name, _)| name).collect();
        let names = names.join(", ");
        return Err(format!(
            "-{option} does not accept '{value}'. Use one of: {names}."
        ));
    };
    Ok(Some(choice))
}

/// As `choose`, where an empty value also keeps the saved choice.
fn saved_or<T: Copy>(
    option: &str,
    value: Option<&str>,
    choices: &[(&str, T)],
) -> Result<Option<T>, String> {
    choose(option, value.filter(|value| !value.is_empty()), choices)
}

/// The colors of the script's printed lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Good,
    Info,
    Bad,
    Heading,
    Plain,
}

/// The tone of a line that carries the script's marker.
pub fn tone_of(line: &str) -> Tone {
    match line.get(..2) {
        Some("[+") => Tone::Good,
        Some("[i") => Tone::Info,
        Some("[!") => Tone::Bad,
        Some("# ") => Tone::Heading,
        _ => Tone::Plain,
    }
}

/// What `status` prints, from the same fields `statusjson` gives.
pub fn status_report(fields: &[(&str, JsonValue)]) -> Vec<(Tone, String)> {
    let field = |wanted: &str| {
        fields
            .iter()
            .find(|(name, _)| *name == wanted)
            .map(|(_, v)| v)
    };
    let on = |name| matches!(field(name), Some(JsonValue::Bool(true)));
    let list = |name| match field(name) {
        Some(JsonValue::List(values)) => values.as_slice(),
        _ => &[],
    };
    let row = |name: &str, good: bool, text: &str| {
        let tone = if good { Tone::Good } else { Tone::Info };
        (tone, format!("  {name:<25}: {text}"))
    };
    let switch = |name: &str, value: bool| row(name, value, if value { "ON" } else { "OFF" });

    let services = list("services");
    let (hosts, dns, proxy) = (on("hosts"), on("dns"), on("proxy"));
    let selected = match services {
        [] => "-".into(),
        _ => services.join(" + "),
    };
    let mut report = vec![
        row("Services", !services.is_empty(), &selected),
        switch("Proxy", proxy),
        switch("Routing (hosts)", hosts),
        switch("Cloudflare DNS rule", dns),
        switch("System DNS (Cloudflare)", on("sysdns")),
        switch("Start automatically", on("task")),
    ];
    let mut bad = |text: String| report.push((Tone::Bad, format!("[!] {text}")));
    if matches!(field("taskproblem"), Some(JsonValue::Text(problem)) if problem == "service") {
        bad("Windows service needs repair.".into());
    }
    let conflicts = list("conflicts");
    if !conflicts.is_empty() {
        bad(format!("Conflicting app running: {}", conflicts.join(", ")));
    }
    if (hosts || dns) && !proxy {
        bad("Proxy stopped. Selected services cannot connect. Press [3] to start.".into());
    }
    report
}

/// The last `count` lines, as `Get-Content -Tail` reads them.
pub fn last_lines(text: &str, count: usize) -> Vec<&str> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines: Vec<&str> = text.lines().rev().take(count).collect();
    lines.reverse();
    lines
}

/// The settings an install writes: the switches, then what `saved` (the installed `service.conf`)
/// holds. The method is never carried over. A saved value the service would reject returns to its
/// default, and the lines say so.
pub fn configure(
    invocation: &Invocation,
    services: Vec<Service>,
    saved: &str,
) -> (ServiceConfig, Vec<Line>) {
    let mut lines = Vec::new();
    let default = ServiceConfig::default();
    let on_off = [("on", true), ("off", false)];
    let config = ServiceConfig {
        mode: invocation.mode,
        services,
        dns: invocation.dns.unwrap_or_else(|| {
            kept(
                &mut lines,
                saved,
                "dns",
                default.dns,
                Dns::from_name,
                Dns::name,
            )
        }),
        bridge: invocation.bridge.unwrap_or_else(|| {
            let read = |value: &str| on_off.iter().find(|(n, _)| *n == value).map(|&(_, v)| v);
            kept(&mut lines, saved, "bridge", default.bridge, read, on_name)
        }),
        tray: invocation.tray.unwrap_or_else(|| {
            let read = |value: &str| on_off.iter().find(|(n, _)| *n == value).map(|&(_, v)| v);
            kept(&mut lines, saved, "tray", default.tray, read, on_name)
        }),
        manual_connect: !kept(
            &mut lines,
            saved,
            "autoconnect",
            true,
            |value| on_off.iter().find(|(n, _)| *n == value).map(|&(_, v)| v),
            on_name,
        ),
        log: invocation.log.unwrap_or_else(|| {
            kept(
                &mut lines,
                saved,
                "log",
                default.log,
                LogLevel::from_name,
                LogLevel::name,
            )
        }),
    };
    (config, lines)
}

fn on_name(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

/// The first line of `saved` that names `key`, ignoring its case as the script does.
fn kept<T: Copy>(
    lines: &mut Vec<Line>,
    saved: &str,
    key: &str,
    default: T,
    read: impl Fn(&str) -> Option<T>,
    name: impl Fn(T) -> &'static str,
) -> T {
    let value = saved.lines().find_map(|line| {
        let start = line.get(..key.len())?;
        let rest = line[key.len()..].strip_prefix('=')?;
        start.eq_ignore_ascii_case(key).then_some(rest)
    });
    let Some(value) = value else {
        return default;
    };
    read(value).unwrap_or_else(|| {
        lines.push(Line::Info(format!(
            "The saved {key} setting '{value}' is not valid. Using {}.",
            name(default)
        )));
        default
    })
}

/// What to do with the note reports quote about a failed installation. `None` leaves it, an empty
/// text removes it. `reason` is the last problem the setup printed.
pub fn install_note(outcome: &Outcome, reason: &str) -> Option<String> {
    match outcome {
        Outcome::Done { .. } => Some(String::new()),
        Outcome::Refused(Refusal::Preflight(4)) => Some("Port 443 is busy".into()),
        Outcome::Refused(_) | Outcome::RolledBack(Cause::Cancelled) => None,
        Outcome::RolledBack(_) | Outcome::Unfinished(_) => {
            let reason = reason.strip_prefix("Setup failed: ").unwrap_or(reason);
            Some(format!("service installation failed: {reason}"))
        }
    }
}

/// What the script says about Roblox after installing or starting.
pub fn roblox_line<S: AsRef<str>>(processes: &[S]) -> Line {
    let running = processes.iter().any(|name| {
        ["RobloxPlayerBeta", "RobloxStudioBeta"]
            .iter()
            .any(|roblox| name.as_ref().eq_ignore_ascii_case(roblox))
    });
    match running {
        true => Line::Info("Roblox is running. Close it and reopen it.".into()),
        false => Line::Ok("Roblox is ready to open.".into()),
    }
}

pub fn conflicts_question() -> &'static str {
    "    Stop them now and disable automatic startup? (Y/N)"
}

pub fn port_question(owner: &PortOwner) -> &'static str {
    match owner.service {
        Some(_) => "    Stop this service and disable automatic startup? (Y/N)",
        None => "    Close this program? (Y/N)",
    }
}

/// The lines above the status and the main menu.
pub fn menu_header(version: &str) -> String {
    let rule = "=".repeat(50);
    format!(
        "{rule}\n         VasleshKon v{version} - Connection manager\n\
         Only selected services use the local proxy.\n\
         Other sites and DNS settings stay unchanged.\n  \
         github.com/atarevals/VasleshKon\n{rule}"
    )
}

/// Only an answer that begins with Y is a yes.
pub fn is_yes(answer: &str) -> bool {
    answer.starts_with(['y', 'Y'])
}

/// The numbered menus of `VasleshKon.bat console`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Menu {
    Main,
    Services,
    Method,
    Dns,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Choice {
    Show(Menu),
    Run(Invocation),
    Exit,
}

/// The menu's own list is shorter than every method `-Mode` accepts.
const MENU_METHODS: [Mode; 13] = [
    Mode::Auto,
    Mode::SplitSni,
    Mode::Split2,
    Mode::Oob2,
    Mode::Oob,
    Mode::OobDis,
    Mode::DisOob,
    Mode::DisOobSni,
    Mode::SplitDis,
    Mode::OobTls,
    Mode::Disorder,
    Mode::TlsRec,
    Mode::Frag,
];

impl Menu {
    pub const fn text(self) -> &'static str {
        match self {
            Self::Main => {
                "  [1] Install / Repair (Discord + Roblox by default)\n  \
                 [2] Uninstall completely\n  [3] Start proxy      (also restarts Discord)\n  \
                 [4] Stop proxy\n  [5] Connection test  (find a working method)\n  \
                 [6] View log\n  [7] Select method    (advanced)\n  \
                 [8] Select services\n  \
                 [9] Cloudflare DNS   (enable or reset 1.1.1.1)\n  [0] Exit"
            }
            Self::Services => {
                "Which services should use VasleshKon?\n  [1] Discord + Roblox\n  \
                 [2] Discord only\n  [3] Roblox only\n  [4] Wattpad only\n  [5] All services\n  [6] YouTube\n  [7] Kick\n  [8] Twitch\n  [9] FiveM\n  \
                 [0] Back"
            }
            Self::Method => {
                "Automatic mode finds a method that works with your provider.\n\
                 Choose a method manually only for troubleshooting.\n  \
                 [1] Automatic       (recommended)\n  \
                 [2] splitsni        (Cloudflare + Google Cloud)\n  \
                 [3] split2          (Zapret multisplit)\n  [4] oob2            (ByeDPI -o1)\n  \
                 [5] oob             (ByeDPI -o1+s)\n  \
                 [6] oobdis          (Vodafone: -o1+s -d3+s)\n  \
                 [7] disoob          (ByeDPI -q1)\n  [8] disoobsni       (ByeDPI -q1+s)\n  \
                 [9] splitdis        (ByeDPI -s1 -d2+s)\n  \
                 [10] oobtls         (tlsrec + oob)\n  [11] disorder\n  [12] tlsrec\n  \
                 [13] frag           (slowest)\n  [0] Back"
            }
            Self::Dns => {
                "System DNS (Cloudflare 1.1.1.1 with encrypted DoH)\n  \
                 [1] Use Cloudflare DNS (automatically rolls back on failure)\n  \
                 [2] Restore automatic DNS (DHCP)\n  [0] Back"
            }
        }
    }

    /// What a typed line does. Anything unknown returns to the main menu.
    pub fn choose(self, answer: &str) -> Choice {
        let run = |action| {
            Choice::Run(Invocation {
                action,
                ..Invocation::default()
            })
        };
        let install = |mode, services: &str| {
            Choice::Run(Invocation {
                action: Action::Install,
                mode,
                services: services.into(),
                ..Invocation::default()
            })
        };
        let number = answer
            .parse::<usize>()
            .ok()
            .filter(|n| n.to_string() == answer);
        match (self, number) {
            (Self::Main, Some(1)) => run(Action::Install),
            (Self::Main, Some(2)) => run(Action::Uninstall),
            (Self::Main, Some(3)) => run(Action::Start),
            (Self::Main, Some(4)) => run(Action::Stop),
            (Self::Main, Some(5)) => run(Action::Test),
            (Self::Main, Some(6)) => run(Action::Log),
            (Self::Main, Some(7)) => Choice::Show(Self::Method),
            (Self::Main, Some(8)) => Choice::Show(Self::Services),
            (Self::Main, Some(9)) => Choice::Show(Self::Dns),
            (Self::Main, Some(0)) => Choice::Exit,
            (Self::Services, Some(n @ 1..=9)) => {
                let services = [
                    "Discord,Roblox",
                    "Discord",
                    "Roblox",
                    "Wattpad",
                    "Discord,Roblox,Wattpad,YouTube,Kick,Twitch,FiveM",
                    "YouTube",
                    "Kick",
                    "Twitch",
                    "FiveM",
                ];
                install(Mode::Auto, services[n - 1])
            }
            (Self::Method, Some(n)) if (1..=MENU_METHODS.len()).contains(&n) => {
                install(MENU_METHODS[n - 1], "")
            }
            (Self::Dns, Some(1)) => run(Action::CfDns),
            (Self::Dns, Some(2)) => run(Action::ResetDns),
            _ => Choice::Show(Self::Main),
        }
    }
}
