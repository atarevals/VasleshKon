//! Every test works in its own temporary folders. The one `vm_` test stops and starts a
//! stand-in Discord, and `tests/vm/profiles/check.ps1` runs it in a disposable VM.
#![cfg(windows)]

use std::fs::{self, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use vk_core::profiles::{BRIDGE_URL, Record, settings_json};
use vk_windows::profiles::*;

const SETTINGS: &[u8] =
    b"\xef\xbb\xbf{\r\n  \"theme\": \"dark\",\r\n  \"name\": \"caf\xe9\"\r\n}\r\n";
const LAUNCHER: &[u8] = b"# mine\r\nchannel = \"stable\"\r\n";

struct Home(PathBuf);

impl Home {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("vk-profiles-{}-{name}", std::process::id()));
        fs::create_dir_all(root.join("roaming")).unwrap();
        fs::create_dir_all(root.join("local")).unwrap();
        Self(root)
    }

    fn profile(&self) -> Profile {
        Profile::new(
            self.0.join("roaming"),
            self.0.join("local"),
            self.0.join("records"),
        )
    }

    fn file(&self, path: &str, content: &[u8]) -> PathBuf {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, content).unwrap();
        path
    }

    fn settings(&self, content: &[u8]) -> PathBuf {
        self.file("roaming/discord/settings.json", content)
    }

    fn launcher(&self, content: &[u8]) -> PathBuf {
        self.file("local/Discord/launcher_settings.toml", content)
    }

    /// Names of everything in a folder, to prove no temporary file is left.
    fn names(&self, folder: &str) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(self.0.join(folder))
            .map(|entries| {
                entries
                    .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }
}

fn outcomes(reports: &[Report]) -> Vec<Outcome> {
    reports
        .iter()
        .map(|report| *report.result.as_ref().unwrap())
        .collect()
}

fn text(path: &Path) -> String {
    String::from_utf8_lossy(&fs::read(path).unwrap()).into_owned()
}

#[test]
fn apply_is_stable_and_clear_returns_the_original_bytes() {
    let home = Home::new("cycle");
    let settings = home.settings(SETTINGS);
    let launcher = home.launcher(LAUNCHER);
    let ptb = home.file("local/DiscordPTB/launcher_settings.toml", b"");
    let profile = home.profile();

    assert_eq!(outcomes(&profile.apply(true)), [Outcome::Written; 3]);
    assert!(
        text(&launcher).starts_with(&format!("new_update_endpoint = \"{BRIDGE_URL}\"\n# mine"))
    );
    assert!(text(&settings).contains("\"DESKTOP_TTI_UPDATE_CHECK_DEADLINE_MS\":8000"));
    assert_eq!(outcomes(&profile.apply(true)), [Outcome::Unchanged; 3]);

    profile.apply(false);
    assert!(text(&settings).contains(":5000"));
    profile.clear();
    assert_eq!(fs::read(&settings).unwrap(), SETTINGS);
    assert_eq!(fs::read(&launcher).unwrap(), LAUNCHER);
    assert_eq!(fs::read(&ptb).unwrap(), b"");

    assert_eq!(home.names("roaming/discord"), ["settings.json"]);
    assert_eq!(home.names("local/Discord"), ["launcher_settings.toml"]);
    assert!(
        home.names("records").is_empty(),
        "{:?}",
        home.names("records")
    );
}

#[test]
fn the_record_outlives_the_program_and_gives_the_default_back() {
    let home = Home::new("record");
    let theirs = br#"{"NEW_UPDATE_ENDPOINT":"https://updates.discord.com/"}"#;
    let settings = home.settings(theirs);
    home.profile().apply(true);
    assert!(text(&settings).contains(BRIDGE_URL));
    // Another run of the program.
    home.profile().clear();
    assert_eq!(fs::read(&settings).unwrap(), theirs);

    // Without a record our own values still go.
    home.profile().apply(true);
    fs::remove_file(home.0.join("records/discord-settings.json")).unwrap();
    home.profile().clear();
    assert!(!text(&settings).contains(BRIDGE_URL));
}

#[test]
fn clear_leaves_no_folder_of_ours_behind() {
    let home = Home::new("tidy");
    home.settings(SETTINGS);
    home.launcher(LAUNCHER);
    let product = home.0.join("local/VasleshKon");
    let profile = Profile::new(
        home.0.join("roaming"),
        home.0.join("local"),
        product.join("discord"),
    );
    profile.apply(true);
    // One Discord is removed before we are: its record has nothing to give back.
    fs::remove_dir_all(home.0.join("roaming/discord")).unwrap();
    profile.clear();
    assert!(
        !product.exists(),
        "{:?}",
        home.names("local/VasleshKon/discord")
    );

    // Anything else in our folder keeps it.
    let other = home.file("local/VasleshKon/window.json", b"{}");
    profile.apply(true);
    profile.clear();
    assert!(other.exists() && !product.join("discord").exists());
}

#[test]
fn without_a_record_clear_takes_only_values_that_are_exactly_ours() {
    let home = Home::new("norecord");
    // A deadline that looks like ours but has no marker, and addresses that are not ours.
    let mine = br#"{"DESKTOP_TTI_UPDATE_CHECK_DEADLINE_MS":8000,"NEW_UPDATE_ENDPOINT":"http://127.0.0.1:443801/"}"#;
    let settings = home.settings(mine);
    let custom = b"new_update_endpoint = \"http://localhost:44380/\"\n";
    let launcher = home.launcher(custom);
    assert_eq!(outcomes(&home.profile().clear()), [Outcome::Unchanged; 2]);
    assert_eq!(fs::read(&settings).unwrap(), mine);
    assert_eq!(fs::read(&launcher).unwrap(), custom);
}

#[test]
fn a_tampered_record_cannot_put_anything_into_a_profile() {
    let home = Home::new("tampered");
    let ours = format!("new_update_endpoint = \"{BRIDGE_URL}\"\nchannel = 1\n");
    let launcher = home.launcher(ours.as_bytes());
    let quoted = format!("\"{BRIDGE_URL}\"");
    let settings = home.settings(format!("{{\"NEW_UPDATE_ENDPOINT\":{quoted}}}").as_bytes());
    let bytes = |text: &str| format!("{:?}", text.as_bytes());
    // Extra lines, extra keys, and a "created" file that was never blank.
    let record = |before: &str, key: &str| {
        format!(
            r#"{{"changes":[{{"key":"{key}","before":{},"after":{}}}],"created":null}}"#,
            bytes(before),
            bytes(&quoted)
        )
    };
    home.file(
        "records/Discord-launcher.json",
        record("\"x\"\nevil = 1", "new_update_endpoint").as_bytes(),
    );
    home.file(
        "records/discord-settings.json",
        record("\"x\",\"evil\":1", "NEW_UPDATE_ENDPOINT").as_bytes(),
    );
    home.profile().clear();
    assert_eq!(text(&launcher), "channel = 1\n");
    assert_eq!(text(&settings), "{}");

    let current = fs::read(&launcher).unwrap();
    let forged = format!(
        r#"{{"changes":[],"created":{{"before":{},"after":{:?}}}}}"#,
        bytes("evil = 1\n"),
        current
    );
    home.file("records/Discord-launcher.json", forged.as_bytes());
    home.profile().clear();
    assert_eq!(fs::read(&launcher).unwrap(), current);
}

#[test]
fn a_custom_endpoint_stays() {
    let home = Home::new("custom");
    let mine = br#"{"NEW_UPDATE_ENDPOINT":"https://mine.test/"}"#;
    let settings = home.settings(mine);
    let launcher = home.launcher(b"new_update_endpoint = \"https://mine.test/\"\n");
    assert_eq!(
        outcomes(&home.profile().apply(true)),
        [Outcome::Unchanged, Outcome::Written]
    );
    assert!(text(&settings).contains("\"https://mine.test/\""));
    home.profile().clear();
    assert_eq!(fs::read(&settings).unwrap(), mine);
    assert_eq!(
        text(&launcher),
        "new_update_endpoint = \"https://mine.test/\"\n"
    );
}

#[test]
fn an_absent_discord_gets_nothing_until_it_appears() {
    let home = Home::new("late");
    let profile = home.profile();
    assert!(!profile.installed());
    assert!(profile.apply(true).is_empty());
    assert!(profile.repair().is_empty());
    assert!(home.names("roaming").is_empty() && home.names("local").is_empty());

    // It is installed later, before it has written any file.
    fs::create_dir_all(home.0.join("local/DiscordCanary")).unwrap();
    assert!(profile.installed());
    assert_eq!(outcomes(&profile.repair()), [Outcome::Written]);
    assert_eq!(outcomes(&profile.repair()), [Outcome::Unchanged]);
    assert_eq!(
        home.names("local/DiscordCanary"),
        ["launcher_settings.toml"]
    );
    // What we created goes again.
    assert_eq!(outcomes(&profile.clear()), [Outcome::Removed]);
    assert!(home.names("local/DiscordCanary").is_empty());
}

#[test]
fn locked_read_only_and_malformed_files_are_reported_and_left() {
    let home = Home::new("refused");
    let settings = home.settings(b"{ not json");
    let launcher = home.launcher(LAUNCHER);
    let canary = home.file("local/DiscordCanary/launcher_settings.toml", LAUNCHER);
    let mut permissions = fs::metadata(&canary).unwrap().permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&canary, permissions).unwrap();
    let held = OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&launcher)
        .unwrap();

    let reports = home.profile().apply(true);
    let result = |path: &Path| {
        let report = reports.iter().find(|r| r.path == path).unwrap();
        report.result.as_ref().unwrap_err()
    };
    assert!(matches!(result(&launcher), ProfileError::Locked));
    assert!(matches!(result(&canary), ProfileError::Io(_)));
    assert!(matches!(result(&settings), ProfileError::Refused(_)));
    drop(held);

    assert_eq!(fs::read(&settings).unwrap(), b"{ not json");
    assert_eq!(fs::read(&launcher).unwrap(), LAUNCHER);
    assert_eq!(fs::read(&canary).unwrap(), LAUNCHER);
    assert_eq!(
        home.names("local/DiscordCanary"),
        ["launcher_settings.toml"]
    );
    assert!(home.names("records").is_empty());
}

#[test]
fn a_concurrent_edit_is_kept_and_the_work_starts_over() {
    let home = Home::new("concurrent");
    let path = home.settings(b"{\"a\":1}");
    let record = home.0.join("records/one.json");

    let mut looks = 0;
    let result = rewrite(&path, &record, |content, stored| {
        looks += 1;
        if looks == 1 {
            // Discord saves while we are deciding.
            fs::write(&path, b"{\"a\":2}").unwrap();
        }
        settings_json(content, true, stored)
    });
    assert_eq!(result.unwrap(), Outcome::Written);
    assert_eq!(looks, 2);
    assert!(text(&path).contains("\"a\":2"));
    assert!(text(&path).contains(BRIDGE_URL));

    // One that never stops writing is reported, and keeps its own content.
    fs::write(&path, b"{\"n\":0}").unwrap();
    let mut count = 0;
    let result = rewrite(&path, &home.0.join("records/two.json"), |content, _| {
        count += 1;
        fs::write(&path, format!("{{\"n\":{count}}}")).unwrap();
        settings_json(content, true, &Record::default())
    });
    assert!(matches!(result, Err(ProfileError::Changing)), "{result:?}");
    assert_eq!(text(&path), format!("{{\"n\":{count}}}"));
    assert_eq!(home.names("roaming/discord"), ["settings.json"]);
    assert!(!home.0.join("records/two.json").exists());
}

#[test]
fn permissions_and_attributes_survive_the_replace() {
    let home = Home::new("acl");
    let settings = home.settings(SETTINGS);
    let run = |program: &str, args: &[&str]| {
        let out = Command::new(program)
            .args(args)
            .arg(&settings)
            .output()
            .unwrap();
        assert!(out.status.success(), "{program} {args:?}");
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    // A rule of its own, which a plain rename over the file would lose.
    Command::new("icacls")
        .arg(&settings)
        .args(["/grant", "*S-1-1-0:(R)"])
        .output()
        .unwrap();
    run("attrib", &["+h"]);
    let (rules, attributes) = (run("icacls", &[]).clone(), run("attrib", &[]));

    assert_eq!(outcomes(&home.profile().apply(true)), [Outcome::Written]);
    // `icacls <file>` prints the path first, so the arguments go before it.
    assert_eq!(run("icacls", &[]), rules);
    assert_eq!(run("attrib", &[]), attributes);
}

#[test]
fn a_restart_with_no_shortcut_says_discord_was_not_found() {
    let home = Home::new("idle");
    fs::create_dir_all(home.0.join("local/Discord")).unwrap();
    // Nothing runs from these folders, and there is no shortcut to open.
    let restart = home.profile().restart_discord();
    assert_eq!(restart, Restart::NoShortcut);
    assert!(
        restart
            .message()
            .unwrap()
            .starts_with("Discord app not found.")
    );
}

#[test]
#[ignore = "stops and starts programs; run through tests/vm/profiles/check.ps1"]
fn vm_restart_reopens_only_what_was_running() {
    // check.ps1 put shortcuts here whose targets each leave a marker file.
    let root = PathBuf::from(r"C:\vk\profile");
    let profile = Profile::new(
        root.join("roaming"),
        root.join("local"),
        root.join("records"),
    );
    let program = root.join(r"local\Discord\app-1\Discord.exe");
    let mut stand_in = Command::new(&program)
        .args(["-n", "600", "127.0.0.1"])
        .spawn()
        .unwrap();

    assert_eq!(profile.restart_discord(), Restart::Reopened);
    assert!(stand_in.try_wait().unwrap().is_some(), "still running");
    let marker = root.join("reopened-Discord.txt");
    let clock = Instant::now();
    while !marker.exists() {
        assert!(clock.elapsed() < Duration::from_secs(60), "never reopened");
        std::thread::sleep(Duration::from_millis(250));
    }
    assert!(!root.join("reopened-PTB.txt").exists());

    // With none running, the stable Discord is opened all the same.
    fs::remove_file(&marker).unwrap();
    assert_eq!(profile.restart_discord(), Restart::Reopened);
    let clock = Instant::now();
    while !marker.exists() {
        assert!(clock.elapsed() < Duration::from_secs(60), "never opened");
        std::thread::sleep(Duration::from_millis(250));
    }
    assert!(!root.join("reopened-PTB.txt").exists());
}
