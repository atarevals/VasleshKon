use vk_core::cli::{
    Action, Choice, Invocation, Menu, Tone, configure, install_note, is_yes, last_lines, parse,
    port_question, roblox_line, status_report, tone_of,
};
use vk_core::config::{Dns, LogLevel, Mode};
use vk_core::install::{Cause, Outcome, Refusal, Step};
use vk_core::preflight::{Flags, Line, PortOwner, Target};
use vk_core::services::Service;
use vk_core::status::JsonValue;

#[test]
fn the_upload_check_is_available_without_setup() {
    assert_eq!(
        parse(&["upload-check"]).unwrap().action,
        Action::UploadCheck
    );
}

#[test]
fn media_and_voice_checks_are_standalone_actions() {
    assert_eq!(parse(&["voice-qos"]).unwrap().action, Action::VoiceQos);
    assert_eq!(
        parse(&["voice-driver"]).unwrap().action,
        Action::VoiceDriver
    );
    assert_eq!(parse(&["udp-check"]).unwrap().action, Action::UdpCheck);
    assert_eq!(parse(&["media-check"]).unwrap().action, Action::MediaCheck);
    assert_eq!(parse(&["voice-check"]).unwrap().action, Action::VoiceCheck);
}

#[test]
fn nothing_means_status_with_every_default() {
    assert_eq!(parse::<&str>(&[]), Ok(Invocation::default()));
    assert_eq!(Invocation::default().action, Action::Status);
}

#[test]
fn every_action_of_the_script_is_known_in_any_case() {
    use Action::*;
    let names = [
        "install",
        "uninstall",
        "start",
        "stop",
        "status",
        "statusjson",
        "test",
        "log",
        "clearlog",
        "fixdiscord",
        "cfdns",
        "resetdns",
        "console",
    ];
    let actions = [
        Install, Uninstall, Start, Stop, Status, StatusJson, Test, Log, ClearLog, FixDiscord,
        CfDns, ResetDns, Menu,
    ];
    for (name, action) in names.into_iter().zip(actions) {
        for written in [name.to_owned(), name.to_uppercase()] {
            assert_eq!(parse(&[&written]).unwrap().action, action, "{written}");
            assert_eq!(parse(&["-Action", &written]).unwrap().action, action);
        }
    }
}

#[test]
fn every_switch_reaches_the_request() {
    let all = [
        "-Action",
        "install",
        "-Mode",
        "OOB2",
        "-Services",
        "Discord,Roblox",
        "-Dns",
        "Quad9",
        "-Bridge",
        "off",
        "-Tray",
        "on",
        "-LogLevel",
        "problems",
        "-NoAppRestart",
        "-NoPrompt",
        "-StopConflicts",
        "-FreePort",
        "-SkipSystemDns",
    ];
    let expected = Invocation {
        action: Action::Install,
        mode: Mode::Oob2,
        services: "Discord,Roblox".into(),
        dns: Some(Dns::Quad9),
        bridge: Some(false),
        tray: Some(true),
        log: Some(LogLevel::Problems),
        flags: Flags {
            no_prompt: true,
            stop_conflicts: true,
            free_port: true,
        },
        no_app_restart: true,
    };
    assert_eq!(parse(&all), Ok(expected));
}

#[test]
fn each_switch_alone_sets_only_itself() {
    let flags = |args: &[&str]| parse(args).unwrap().flags;
    let none = Flags::default();
    assert_eq!(
        flags(&["-NoPrompt"]),
        Flags {
            no_prompt: true,
            ..none
        }
    );
    assert_eq!(
        flags(&["-StopConflicts"]),
        Flags {
            stop_conflicts: true,
            ..none
        }
    );
    assert_eq!(
        flags(&["-FreePort"]),
        Flags {
            free_port: true,
            ..none
        }
    );
    assert!(parse(&["-NoAppRestart"]).unwrap().no_app_restart);
    assert_eq!(parse(&["-SkipSystemDns"]), Ok(Invocation::default()));
}

#[test]
fn arguments_bind_as_powershell_binds_them() {
    let same = |a: &[&str], b: &[&str]| assert_eq!(parse(a).unwrap(), parse(b).unwrap(), "{a:?}");
    same(
        &[
            "install", "split2", "Discord", "google", "off", "off", "normal",
        ],
        &[
            "-Action",
            "install",
            "-Mode",
            "split2",
            "-Services",
            "Discord",
            "-Dns",
            "google",
            "-Bridge",
            "off",
            "-Tray",
            "off",
            "-LogLevel",
            "normal",
        ],
    );
    // A named value leaves its place to the next unnamed one.
    same(&["-Mode", "frag", "install"], &["install", "frag"]);
    same(&["-action:install"], &["install"]);
    same(
        &["-Act", "install", "-serv", "Wattpad"],
        &["install", "-Services", "Wattpad"],
    );
}

#[test]
fn an_empty_value_keeps_the_saved_choice() {
    let empty = [
        "-Dns",
        "",
        "-Bridge",
        "",
        "-Tray",
        "",
        "-LogLevel",
        "",
        "-Services",
        "",
    ];
    assert_eq!(parse(&empty), Ok(Invocation::default()));
}

#[test]
fn a_mistake_is_refused_with_the_name_of_what_is_wrong() {
    for (arguments, expected) in [
        (&["bogus"][..], "-Action does not accept 'bogus'."),
        (&["-Mode", "fast"], "-Mode does not accept 'fast'."),
        (&["-Mode", ""], "-Mode does not accept ''."),
        (&["-Dns", "isp"], "-Dns does not accept 'isp'."),
        (&["-Bridge", "yes"], "-Bridge does not accept 'yes'."),
        (&["uninstall", "-Nope"], "Unknown option: -Nope."),
        // `-S` could be Services, StopConflicts or SkipSystemDns.
        (&["-S", "x"], "Unknown option: -S."),
        (&["-"], "Unknown option: -."),
        (&["-Mode"], "-Mode needs a value."),
        (&["-Services", "-NoPrompt"], "-Services needs a value."),
        (&["-Mode", "auto", "-Mode", "frag"], "-Mode is given twice."),
        (&["-NoPrompt", "-NoPrompt"], "-NoPrompt is given twice."),
        (&["-NoPrompt:$false"], "-NoPrompt takes no value."),
        (
            &["status", "auto", "", "", "", "", "", "more"],
            "Unexpected argument: more.",
        ),
    ] {
        let error = parse(arguments).expect_err(&format!("{arguments:?}"));
        assert!(error.starts_with(expected), "{arguments:?}: {error}");
    }
}

fn fields(
    on: &[&str],
    services: &[&str],
    problem: &str,
    conflicts: &[&str],
) -> Vec<(&'static str, JsonValue)> {
    let owned = |values: &[&str]| JsonValue::List(values.iter().map(|&v| v.into()).collect());
    let mut fields: Vec<(&'static str, JsonValue)> = ["hosts", "dns", "sysdns", "proxy", "task"]
        .into_iter()
        .map(|name| (name, JsonValue::Bool(on.contains(&name))))
        .collect();
    fields.push(("services", owned(services)));
    fields.push(("taskproblem", JsonValue::Text(problem.into())));
    fields.push(("conflicts", owned(conflicts)));
    fields
}

#[test]
fn status_prints_the_script_rows() {
    let report = status_report(&fields(
        &["hosts", "proxy", "task"],
        &["Discord", "Roblox"],
        "",
        &[],
    ));
    let text: Vec<&str> = report.iter().map(|(_, line)| line.as_str()).collect();
    assert_eq!(
        text,
        [
            "  Services                 : Discord + Roblox",
            "  Proxy                    : ON",
            "  Routing (hosts)          : ON",
            "  Cloudflare DNS rule      : OFF",
            "  System DNS (Cloudflare)  : OFF",
            "  Start automatically      : ON",
        ]
    );
    assert_eq!(report[0].0, Tone::Good);
    assert_eq!(report[3].0, Tone::Info);
}

#[test]
fn status_names_what_is_wrong() {
    let report = status_report(&fields(&["dns"], &[], "service", &["GoodbyeDPI", "Zapret"]));
    assert_eq!(
        report[0],
        (Tone::Info, "  Services                 : -".into())
    );
    let bad: Vec<&str> = report
        .iter()
        .filter(|(tone, _)| *tone == Tone::Bad)
        .map(|(_, line)| line.as_str())
        .collect();
    assert_eq!(
        bad,
        [
            "[!] Windows service needs repair.",
            "[!] Conflicting app running: GoodbyeDPI, Zapret",
            "[!] Proxy stopped. Selected services cannot connect. Press [3] to start.",
        ]
    );
    // A leftover scheduled task is not a service to repair, and nothing routed is not a stop.
    let clean = status_report(&fields(&[], &[], "legacy", &[]));
    assert!(clean.iter().all(|(tone, _)| *tone != Tone::Bad));
}

#[test]
fn a_marker_gives_a_line_its_color() {
    for (line, tone) in [
        ("[+] ok", Tone::Good),
        ("[i] note", Tone::Info),
        ("[!] bad", Tone::Bad),
        ("# Checks", Tone::Heading),
        ("  row", Tone::Plain),
        ("", Tone::Plain),
        ("é", Tone::Plain),
    ] {
        assert_eq!(tone_of(line), tone, "{line:?}");
    }
}

#[test]
fn the_log_shows_its_last_lines() {
    let text = "\u{feff}one\r\ntwo\nthree\r\n";
    assert_eq!(last_lines(text, 2), ["two", "three"]);
    assert_eq!(last_lines(text, 40), ["one", "two", "three"]);
    assert_eq!(last_lines("", 40), [""; 0]);
}

/// The original writes these lines. It carries a broken saved value into them, which its own
/// service rejects, and the rewrite uses the default and says so.
#[test]
fn saved_settings_carry_over_as_the_original_recorded() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/windows/settings.json"
    ))
    .unwrap();
    let cases = fixture["cases"].as_array().unwrap();
    assert!(cases.len() > 10);
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let services: Vec<Service> = case["selected"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|s| {
                Service::ALL
                    .into_iter()
                    .find(|k| Some(k.name()) == s.as_str())
            })
            .collect();
        if services.is_empty() {
            continue;
        }
        let arguments: Vec<&str> = [
            ("-Mode", "mode"),
            ("-Dns", "dns"),
            ("-Bridge", "bridge"),
            ("-Tray", "tray"),
            ("-LogLevel", "loglevel"),
        ]
        .into_iter()
        .filter_map(|(option, key)| Some((option, case[key].as_str()?)))
        .filter(|(_, value)| !value.is_empty())
        .flat_map(|(option, value)| [option, value])
        .collect();
        let invocation = parse(&arguments).unwrap();
        let (config, lines) = configure(&invocation, services, case["conf"].as_str().unwrap());
        let written: Vec<String> = config.to_file_text().lines().map(str::to_owned).collect();
        let original: Vec<&str> = case["lines"]
            .as_array()
            .unwrap()
            .iter()
            .map(|line| line.as_str().unwrap())
            .collect();
        if case["checkExit"] == 0 {
            assert_eq!(written, original, "{name}");
            assert!(lines.is_empty(), "{name}");
        } else {
            assert_eq!(written[2], "dns=auto", "{name}");
            assert!(
                matches!(&lines[..], [Line::Info(text)] if text.contains("dns")),
                "{name}: {lines:?}"
            );
        }
    }
}

#[test]
fn every_broken_saved_option_is_reported() {
    let saved = "dns=x\r\nbridge=ON\r\ntray=\r\nlog=loud\r\n";
    let (config, lines) = configure(&Invocation::default(), vec![Service::Roblox], saved);
    assert_eq!(
        config,
        vk_core::config::ServiceConfig {
            services: vec![Service::Roblox],
            ..Default::default()
        }
    );
    assert_eq!(lines.len(), 4, "{lines:?}");
}

#[test]
fn the_install_note_follows_the_outcome() {
    let done = Outcome::Done { warnings: vec![] };
    assert_eq!(install_note(&done, "old"), Some(String::new()));
    let busy = Outcome::Refused(Refusal::Preflight(4));
    assert_eq!(install_note(&busy, ""), Some("Port 443 is busy".into()));
    let failed = Outcome::RolledBack(Cause::Failed(Step::SetTray));
    let note = install_note(&failed, "Access is denied.");
    assert_eq!(
        note,
        Some("service installation failed: Access is denied.".into())
    );
    for untouched in [
        Outcome::Refused(Refusal::Preflight(3)),
        Outcome::Refused(Refusal::Cancelled),
        Outcome::RolledBack(Cause::Cancelled),
    ] {
        assert_eq!(install_note(&untouched, "x"), None, "{untouched:?}");
    }
}

#[test]
fn roblox_is_named_only_when_it_runs() {
    let running = Line::Info("Roblox is running. Close it and reopen it.".into());
    assert_eq!(roblox_line(&["explorer", "robloxplayerbeta"]), running);
    assert_eq!(roblox_line(&["RobloxStudioBeta"]), running);
    let ready = Line::Ok("Roblox is ready to open.".into());
    assert_eq!(roblox_line(&["explorer", "Roblox"]), ready);
}

#[test]
fn only_y_means_yes() {
    for yes in ["y", "Y", "yes", "Yeah"] {
        assert!(is_yes(yes), "{yes}");
    }
    for no in ["", "n", "no", " y", "ok", "1"] {
        assert!(!is_yes(no), "{no:?}");
    }
    let mut owner = PortOwner {
        name: "nginx".into(),
        label: "nginx (PID 1)".into(),
        service: None,
        target: Target::Process { pid: 1, started: 0 },
    };
    assert!(port_question(&owner).contains("Close this program?"));
    owner.service = Some("Web".into());
    assert!(port_question(&owner).contains("Stop this service"));
}

#[test]
fn the_menus_run_what_the_batch_file_runs() {
    let ran = |menu: Menu, answer: &str| match menu.choose(answer) {
        Choice::Run(invocation) => invocation,
        other => panic!("{menu:?} {answer}: {other:?}"),
    };
    let main = ["install", "uninstall", "start", "stop", "test", "log"];
    for (number, action) in (1..).zip(main) {
        let expected = parse(&[action]).unwrap();
        assert_eq!(ran(Menu::Main, &number.to_string()), expected, "{action}");
    }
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
    for (number, list) in (1..).zip(services) {
        let expected = parse(&["install", "-Services", list]).unwrap();
        assert_eq!(ran(Menu::Services, &number.to_string()), expected, "{list}");
    }
    let methods = [
        "auto",
        "splitsni",
        "split2",
        "oob2",
        "oob",
        "oobdis",
        "disoob",
        "disoobsni",
        "splitdis",
        "oobtls",
        "disorder",
        "tlsrec",
        "frag",
    ];
    for (number, mode) in (1..).zip(methods) {
        let expected = parse(&["install", "-Mode", mode]).unwrap();
        assert_eq!(ran(Menu::Method, &number.to_string()), expected, "{mode}");
        assert!(Menu::Method.text().contains(&format!("[{number}] ")));
    }
    assert_eq!(ran(Menu::Dns, "1"), parse(&["cfdns"]).unwrap());
    assert_eq!(ran(Menu::Dns, "2"), parse(&["resetdns"]).unwrap());

    assert_eq!(Menu::Main.choose("7"), Choice::Show(Menu::Method));
    assert_eq!(Menu::Main.choose("8"), Choice::Show(Menu::Services));
    assert_eq!(Menu::Main.choose("9"), Choice::Show(Menu::Dns));
    assert_eq!(Menu::Main.choose("0"), Choice::Exit);
    for (menu, answer) in [
        (Menu::Main, ""),
        (Menu::Main, "01"),
        (Menu::Main, "+1"),
        (Menu::Main, "10"),
        (Menu::Services, "0"),
        (Menu::Services, "10"),
        (Menu::Method, "14"),
        (Menu::Method, "0"),
        (Menu::Dns, "3"),
    ] {
        assert_eq!(
            menu.choose(answer),
            Choice::Show(Menu::Main),
            "{menu:?} {answer:?}"
        );
    }
}
