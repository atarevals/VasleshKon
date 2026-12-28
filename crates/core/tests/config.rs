use serde_json::Value;
use vk_core::config::{ConfigError, Dns, LogLevel, Mode, ServiceConfig, resolve_selection};
use vk_core::services::Service::{self, Discord, Roblox, Wattpad};

fn invalid(key: &'static str, value: &str) -> ConfigError {
    ConfigError::InvalidValue {
        key,
        value: value.into(),
    }
}

#[test]
fn accepts_the_two_reference_files() {
    assert_eq!(
        ServiceConfig::parse("mode=auto\r\nservices=Discord,Roblox\r\n"),
        Ok(ServiceConfig::default())
    );
    assert_eq!(
        ServiceConfig::parse(
            "mode=splitsni\r\nservices=Wattpad\r\ndns=quad9\r\nbridge=off\r\ntray=off\r\nlog=problems\r\n"
        ),
        Ok(ServiceConfig {
            mode: Mode::SplitSni,
            services: vec![Wattpad],
            dns: Dns::Quad9,
            bridge: false,
            tray: false,
            manual_connect: false,
            log: LogLevel::Problems,
        })
    );
}

#[test]
fn rejects_bad_files_with_the_reason() {
    let base = "mode=auto\nservices=Discord\n";
    let cases = [
        // The five rejected reference files.
        (
            "mode=auto\nservices=Discord,Discord\n".into(),
            ConfigError::DuplicateService(Discord),
        ),
        (
            "mode=auto\nservices=discord\n".into(),
            invalid("services", "discord"),
        ),
        ("mode=auto\nservices=\n".into(), invalid("services", "")),
        (
            format!("{base}dns=auto\ndns=auto\n"),
            ConfigError::DuplicateKey("dns"),
        ),
        (
            format!("{base}extra=1\n"),
            ConfigError::UnknownKey("extra".into()),
        ),
        // Lines and keys.
        (
            "mode=auto\r\r\nservices=Discord\r\n".into(),
            ConfigError::MalformedLine(String::new()),
        ),
        (String::new(), ConfigError::MissingKey("mode")),
        ("services=Discord\n".into(), ConfigError::MissingKey("mode")),
        ("mode=auto\n".into(), ConfigError::MissingKey("services")),
        (
            format!("{base}\n"),
            ConfigError::MalformedLine(String::new()),
        ),
        (
            format!("{base}tray\n"),
            ConfigError::MalformedLine("tray".into()),
        ),
        (
            format!("{base}=on\n"),
            ConfigError::MalformedLine("=on".into()),
        ),
        (
            format!("{base}Tray=on\n"),
            ConfigError::UnknownKey("Tray".into()),
        ),
        (
            format!("\u{feff}\u{feff}{base}"),
            ConfigError::UnknownKey("\u{feff}mode".into()),
        ),
        // Values.
        (
            "mode=AUTO\nservices=Discord\n".into(),
            invalid("mode", "AUTO"),
        ),
        (
            "mode=auto=x\nservices=Discord\n".into(),
            invalid("mode", "auto=x"),
        ),
        (
            "mode=auto\nservices=Discord, Roblox\n".into(),
            invalid("services", "Discord, Roblox"),
        ),
        (
            "mode=auto\nservices=Discord,\n".into(),
            invalid("services", "Discord,"),
        ),
        (format!("{base}dns=\n"), invalid("dns", "")),
        (format!("{base}bridge=yes\n"), invalid("bridge", "yes")),
        (format!("{base}tray=On\n"), invalid("tray", "On")),
        (format!("{base}log=on \n"), invalid("log", "on ")),
    ];
    for (text, reason) in cases {
        assert_eq!(ServiceConfig::parse(&text), Err(reason), "{text:?}");
    }
}

#[test]
fn matches_the_compiled_service_on_every_captured_file() {
    let mut checked = 0;
    for case in fixture("config") {
        let Some(bytes) = base64(&case["inputB64"]) else {
            continue; // The missing-file case has no content.
        };
        let accepted = ServiceConfig::parse_bytes(&bytes).is_ok();
        assert_eq!(accepted, case["exit"] == 0, "{}", case["name"]);
        checked += 1;
    }
    assert!(checked >= 90, "only {checked} cases ran");
}

#[test]
fn writes_the_captured_installer_bytes() {
    let mut checked = 0;
    for case in fixture("settings") {
        // The original can carry an invalid saved value forward. A typed config cannot.
        if case["checkExit"] != 0 {
            continue;
        }
        let saved = base64(&case["savedB64"]).unwrap();
        let config = ServiceConfig::parse_bytes(&saved).unwrap();
        assert_eq!(config.to_file_text().as_bytes(), saved, "{}", case["name"]);
        checked += 1;
    }
    assert!(checked >= 10, "only {checked} cases ran");
}

#[test]
fn resolves_every_captured_selection() {
    let mut checked = 0;
    for case in fixture("selection") {
        let installed: Option<Vec<Service>> = strings(&case["installed"])
            .iter()
            .map(|name| Service::ALL.into_iter().find(|s| s.name() == *name))
            .collect();
        // Unknown installed names come from hosts or NRPT and never become a Service.
        let Some(installed) = installed else {
            assert!(case["error"].is_string(), "{}", case["name"]);
            continue;
        };
        match resolve_selection(case["services"].as_str().unwrap(), &installed) {
            Ok(services) => {
                let names: Vec<_> = services.iter().map(|s| s.name()).collect();
                assert_eq!(names, strings(&case["resolved"]), "{}", case["name"]);
            }
            // The original returns an empty list here and fails later, at service start.
            Err(ConfigError::EmptySelection) => {
                assert!(strings(&case["resolved"]).is_empty(), "{}", case["name"]);
            }
            Err(error) => {
                let expected = case["error"].as_str().unwrap().replace(
                    "Choose from: Discord, Roblox, Wattpad",
                    "Choose from: Discord, Roblox, Wattpad, YouTube, Kick, Twitch, FiveM",
                );
                assert_eq!(expected, error.to_string(), "{}", case["name"]);
            }
        }
        checked += 1;
    }
    assert!(checked >= 40, "only {checked} cases ran");
}

fn fixture(name: &str) -> Vec<Value> {
    let path = format!(
        "{}/../../tests/fixtures/windows/{name}.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(&path).expect(&path);
    let text = text.trim_start_matches('\u{feff}');
    let mut root: Value = serde_json::from_str(text).expect(&path);
    serde_json::from_value(root["cases"].take()).expect(&path)
}

fn strings(value: &Value) -> Vec<&str> {
    let items = value.as_array().map(Vec::as_slice).unwrap_or_default();
    items.iter().map(|item| item.as_str().unwrap()).collect()
}

fn base64(value: &Value) -> Option<Vec<u8>> {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let (mut bytes, mut buffer, mut bits) = (Vec::new(), 0u32, 0);
    for symbol in value.as_str()?.bytes().filter(|symbol| *symbol != b'=') {
        let index = ALPHABET.iter().position(|known| *known == symbol).unwrap();
        buffer = buffer << 6 | index as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push((buffer >> bits) as u8);
        }
    }
    Some(bytes)
}

#[test]
fn round_trips_every_choice_and_keeps_file_order() {
    assert_eq!(Mode::ALL.len(), 20);
    for &mode in Mode::ALL {
        for &dns in Dns::ALL {
            for &log in LogLevel::ALL {
                for (bridge, tray) in [(true, true), (true, false), (false, true), (false, false)] {
                    let config = ServiceConfig {
                        mode,
                        services: vec![Wattpad, Discord],
                        dns,
                        bridge,
                        tray,
                        manual_connect: !bridge,
                        log,
                    };
                    assert_eq!(ServiceConfig::parse(&config.to_file_text()), Ok(config));
                }
            }
        }
    }
}

#[test]
fn normalizes_the_cli_selection() {
    let cases: [(&str, &[Service], &[Service]); 7] = [
        ("Wattpad,discord,Discord", &[], &[Discord, Wattpad]),
        ("ROBLOX", &[Discord], &[Roblox]),
        ("roblox , \tdiscord", &[], &[Discord, Roblox]),
        (",Discord,,", &[], &[Discord]),
        ("", &[], &[Discord, Roblox]),
        ("", &[Wattpad], &[Wattpad]),
        ("", &[Wattpad, Discord, Wattpad], &[Discord, Wattpad]),
    ];
    for (requested, installed, expected) in cases {
        assert_eq!(
            resolve_selection(requested, installed).as_deref(),
            Ok(expected),
            "{requested:?}"
        );
    }
}

#[test]
fn streaming_services_are_opt_in() {
    let chosen = resolve_selection("FiveM,youtube,kick,twitch", &[]).unwrap();
    assert_eq!(
        chosen.iter().map(|s| s.name()).collect::<Vec<_>>(),
        ["YouTube", "Kick", "Twitch", "FiveM"]
    );
    assert_eq!(resolve_selection("", &[]).unwrap(), [Discord, Roblox]);
}

#[test]
fn rejects_unknown_and_empty_cli_selections() {
    let error = resolve_selection("Discord,Steam,,twitch", &[]).unwrap_err();
    assert_eq!(
        error.to_string(),
        "Unknown service: Steam. Choose from: Discord, Roblox, Wattpad, YouTube, Kick, Twitch, FiveM"
    );
    for outer_space in [" Discord", "Discord ", " "] {
        assert_eq!(
            resolve_selection(outer_space, &[Discord]),
            Err(ConfigError::UnknownServices(vec![outer_space.into()]))
        );
    }
    assert_eq!(
        resolve_selection(" , ", &[Discord]),
        Err(ConfigError::EmptySelection)
    );
}
