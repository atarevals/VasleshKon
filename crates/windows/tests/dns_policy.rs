//! The DNS rule and system DNS planning against a pretend computer. Nothing here changes
//! Windows; the writes are checked in the VM by tests\vm\routing.
#![cfg(windows)]

use std::cell::RefCell;
use std::fs;
use std::io;
use std::net::{IpAddr, Ipv4Addr};
use std::path::PathBuf;

use vk_core::services::Service;
use vk_core::wmi::WmiError;
use vk_windows::dns_policy::*;

const DHCP: Ipv4Addr = Ipv4Addr::new(192, 168, 1, 1);
const OWN: Ipv4Addr = Ipv4Addr::new(10, 0, 0, 53);

#[derive(Default)]
struct Machine {
    rules: Vec<Rule>,
    adapters: Vec<Adapter>,
    doh: Vec<IpAddr>,
    log: Vec<String>,
    /// Names the system resolver can answer.
    resolves: bool,
    loopback_after: usize,
    /// WMI fails with this code, as on a PC without the class for DNS rules.
    broken: Option<u32>,
    /// The registry holds a rule of ours. `None` when it cannot be read.
    stored: Option<bool>,
    /// Rules with these names and adapters with these ids refuse changes.
    stuck: Vec<String>,
}

struct Fake(RefCell<Machine>);

impl Fake {
    fn new(adapters: Vec<Adapter>) -> Self {
        Self(RefCell::new(Machine {
            adapters,
            resolves: true,
            ..Machine::default()
        }))
    }

    fn refuse(&self, name: &str) -> io::Result<()> {
        match self.0.borrow().stuck.iter().any(|s| s == name) {
            true => Err(io::Error::other("refused")),
            false => Ok(()),
        }
    }
}

impl System for Fake {
    fn rules(&self) -> io::Result<Vec<Rule>> {
        match self.0.borrow().broken {
            Some(code) => Err(io::Error::other(WmiError {
                code,
                ..WmiError::default()
            })),
            None => Ok(self.0.borrow().rules.clone()),
        }
    }

    fn has_stored_rule(&self) -> io::Result<bool> {
        let stored = self.0.borrow().stored;
        stored.ok_or_else(|| io::Error::other("unreadable"))
    }

    fn add_rule(&self, rule: &Rule) -> io::Result<()> {
        let mut rule = rule.clone();
        rule.name = format!("{{{}}}", self.0.borrow().rules.len() + 1);
        self.0.borrow_mut().rules.push(rule);
        Ok(())
    }

    fn remove_rule(&self, name: &str) -> io::Result<()> {
        self.refuse(name)?;
        self.0.borrow_mut().rules.retain(|rule| rule.name != name);
        Ok(())
    }

    fn adapters(&self) -> io::Result<Vec<Adapter>> {
        Ok(self.0.borrow().adapters.clone())
    }

    fn set_servers(&self, id: &str, v6: bool, servers: &[IpAddr]) -> io::Result<()> {
        self.refuse(id)?;
        let mut machine = self.0.borrow_mut();
        machine.log.push(format!("{id} v6={v6} {servers:?}"));
        let adapter = machine.adapters.iter_mut().find(|a| a.id == id).unwrap();
        if servers.is_empty() {
            // Windows resets both families, whichever was asked for.
            (adapter.static_v4, adapter.static_v6) = (false, false);
            (adapter.v4, adapter.v6) = (vec![DHCP], Vec::new());
        } else if v6 {
            adapter.static_v6 = true;
            adapter.v6 = servers
                .iter()
                .filter_map(|s| match s {
                    IpAddr::V6(v6) => Some(*v6),
                    IpAddr::V4(_) => None,
                })
                .collect();
        } else {
            adapter.static_v4 = true;
            adapter.v4 = servers
                .iter()
                .filter_map(|s| match s {
                    IpAddr::V4(v4) => Some(*v4),
                    IpAddr::V6(_) => None,
                })
                .collect();
        }
        Ok(())
    }

    fn register_doh(&self, server: IpAddr, _: &str) -> io::Result<()> {
        self.0.borrow_mut().doh.push(server);
        Ok(())
    }

    fn flush(&self) -> io::Result<()> {
        Ok(())
    }

    fn resolve(&self, name: &str) -> Vec<IpAddr> {
        let mut machine = self.0.borrow_mut();
        if name.starts_with("VasleshKon-") {
            machine.log.push(name.to_owned());
            if machine.loopback_after == 0 {
                return vec![Ipv4Addr::LOCALHOST.into()];
            }
            machine.loopback_after -= 1;
            return Vec::new();
        }
        match machine.resolves {
            true => vec![Ipv4Addr::new(104, 16, 132, 229).into()],
            false => Vec::new(),
        }
    }

    fn pause(&self) {}
}

fn adapter(index: u32, name: &str, v4: Ipv4Addr, by_hand: bool) -> Adapter {
    Adapter {
        index,
        id: format!("{{{index}}}"),
        name: name.to_owned(),
        description: "Intel(R) Ethernet".to_owned(),
        up: true,
        hardware: true,
        v4: vec![v4],
        v6: Vec::new(),
        static_v4: by_hand,
        static_v6: false,
        global_v6: false,
    }
}

fn backup(name: &str) -> PathBuf {
    let program = std::env::current_exe().unwrap();
    let path = program.with_file_name(format!("dns-{name}.json"));
    let _ = fs::remove_file(&path);
    path
}

fn foreign() -> Rule {
    Rule {
        name: "{company}".to_owned(),
        comment: "Company VPN".to_owned(),
        display_name: "VasleshKon:Discord".to_owned(),
        namespaces: vec![".corp.example".to_owned()],
        servers: vec!["10.1.1.1".to_owned()],
    }
}

#[test]
fn only_discord_selects_the_exact_attachment_host() {
    let host = "discord-attachments-uploads-prd.storage.googleapis.com";
    let rule = rule_for(&[Service::Discord]);
    assert!(rule.namespaces.iter().any(|name| name == host));
    assert!(
        !rule
            .namespaces
            .iter()
            .any(|name| name.ends_with("googleapis.com") && name != host)
    );
    assert!(
        !rule_for(&[Service::Roblox])
            .namespaces
            .iter()
            .any(|name| name == host)
    );
}

#[test]
fn the_rule_includes_exact_names_and_foreign_rules_stay() {
    let rule = rule_for(&[Service::Discord, Service::Roblox]);
    assert_eq!(rule.comment, "VasleshKon");
    assert_eq!(rule.display_name, "VasleshKon:Discord,Roblox");
    assert_eq!(rule.servers, ["127.53.53.53"]);
    assert_eq!(rule.namespaces[..2], ["discord.com", ".discord.com"]);
    let zones = Service::Discord.zones().len() + Service::Roblox.zones().len();
    assert_eq!(rule.namespaces.len(), 2 * zones + 1);

    let fake = Fake::new(Vec::new());
    fake.0.borrow_mut().rules.push(foreign());
    set_rules(&fake, &[Service::Discord]).unwrap();
    set_rules(&fake, &[Service::Wattpad]).unwrap();
    let names: Vec<_> = fake
        .0
        .borrow()
        .rules
        .iter()
        .map(|r| r.display_name.clone())
        .collect();
    assert_eq!(names, ["VasleshKon:Discord", "VasleshKon:Wattpad"]);
    assert!(remove_rules(&fake).unwrap().is_empty());
    assert_eq!(fake.0.borrow().rules, [foreign()]);
}

#[test]
fn a_rule_that_stays_is_reported_and_not_doubled() {
    let fake = Fake::new(Vec::new());
    set_rules(&fake, &[Service::Discord]).unwrap();
    let name = fake.0.borrow().rules[0].name.clone();
    fake.0.borrow_mut().stuck.push(name.clone());
    assert_eq!(remove_rules(&fake).unwrap(), [name]);
    assert!(set_rules(&fake, &[Service::Discord]).is_err());
    assert_eq!(fake.0.borrow().rules.len(), 1);
}

#[test]
fn the_rule_is_tested_six_times_under_the_first_zone() {
    let fake = Fake::new(Vec::new());
    fake.0.borrow_mut().loopback_after = 5;
    assert!(test_rules(&fake, &[Service::Roblox], 42));
    assert_eq!(fake.0.borrow().log[0], "VasleshKon-42.roblox.com");
    assert_eq!(fake.0.borrow().log.len(), 6);
    fake.0.borrow_mut().loopback_after = 6;
    assert!(!test_rules(&fake, &[Service::Roblox], 42));
}

#[test]
fn only_physical_connected_adapters_are_touched() {
    let real = adapter(1, "Ethernet", DHCP, false);
    assert!(active(&real));
    let wireless = Adapter {
        hardware: false,
        description: "Wireless LAN".to_owned(),
        ..real.clone()
    };
    assert!(active(&wireless));
    for other in [
        Adapter {
            up: false,
            ..real.clone()
        },
        Adapter {
            name: "vEthernet (WSL)".to_owned(),
            ..real.clone()
        },
        Adapter {
            hardware: false,
            description: "Software Loopback".to_owned(),
            ..real.clone()
        },
    ] {
        assert!(!active(&other), "{}", other.name);
    }
}

#[test]
fn cloudflare_is_set_and_each_adapter_goes_back_as_it_was() {
    let mut wifi = adapter(2, "Wi-Fi", OWN, true);
    wifi.global_v6 = true;
    let fake = Fake::new(vec![adapter(1, "Ethernet", DHCP, false), wifi]);
    let before = fake.0.borrow().adapters.clone();
    let path = backup("round");

    let done = set_cloudflare(&fake, &path).unwrap();
    assert_eq!(
        done,
        Cloudflare::Set {
            doh: true,
            failed: Vec::new()
        }
    );
    assert_eq!(fake.0.borrow().doh.len(), 4);
    assert!(fake.0.borrow().adapters[1].static_v6);
    assert!(!fake.0.borrow().adapters[0].static_v6);
    // The original reads ifIndex, v4 and v6.
    let text = fs::read_to_string(&path).unwrap();
    assert!(
        text.starts_with(r#"[{"ifIndex":1,"name":"Ethernet","v4":["192.168.1.1"],"v6":[]"#),
        "{text}"
    );

    // A second run keeps the first backup.
    set_cloudflare(&fake, &path).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), text);

    restore(&fake, &path).unwrap();
    assert!(!path.exists());
    // The DHCP adapter returns to automatic, unlike in the original.
    assert_eq!(fake.0.borrow().adapters, before);
}

#[test]
fn a_family_set_by_hand_survives_the_reset_of_the_other() {
    for by_hand_v6 in [false, true] {
        let mut mixed = adapter(1, "Ethernet", DHCP, false);
        mixed.global_v6 = true;
        if by_hand_v6 {
            (mixed.v6, mixed.static_v6) = (vec!["fd00::53".parse().unwrap()], true);
        } else {
            (mixed.v4, mixed.static_v4) = (vec![OWN], true);
        }
        let fake = Fake::new(vec![mixed.clone()]);
        let path = backup(&format!("mixed-{by_hand_v6}"));
        set_cloudflare(&fake, &path).unwrap();
        restore(&fake, &path).unwrap();
        assert_eq!(fake.0.borrow().adapters, [mixed]);
    }
}

#[test]
fn nothing_resolving_puts_the_settings_back() {
    let fake = Fake::new(vec![adapter(1, "Ethernet", OWN, true)]);
    fake.0.borrow_mut().resolves = false;
    let path = backup("silent");
    let done = set_cloudflare(&fake, &path).unwrap();
    assert_eq!(
        done,
        Cloudflare::NotAnswering {
            unrestored: Vec::new()
        }
    );
    assert_eq!(fake.0.borrow().adapters[0].v4, [OWN]);
    assert!(!path.exists());
}

#[test]
fn without_a_backup_or_an_adapter_nothing_changes() {
    let fake = Fake::new(vec![adapter(1, "Ethernet", DHCP, false)]);
    let folder = backup("missing").join("no such folder.json");
    assert!(set_cloudflare(&fake, &folder).is_err());
    assert!(fake.0.borrow().log.is_empty());

    let none = Fake::new(Vec::new());
    let done = set_cloudflare(&none, &backup("none")).unwrap();
    assert_eq!(done, Cloudflare::NoAdapter);
}

#[test]
fn a_partial_restore_is_an_error_that_keeps_the_backup() {
    let adapters = vec![
        adapter(1, "Ethernet", OWN, true),
        adapter(2, "Wi-Fi", OWN, true),
    ];
    let fake = Fake::new(adapters);
    let path = backup("partial");
    set_cloudflare(&fake, &path).unwrap();
    fake.0.borrow_mut().stuck.push("{2}".to_owned());

    let problems = restore(&fake, &path).unwrap_err();
    assert_eq!(
        problems,
        ["Wi-Fi: refused", "Wi-Fi: IPv4 DNS differs from the backup"]
    );
    assert!(path.exists());
    assert_eq!(fake.0.borrow().adapters[0].v4, [OWN]);

    fake.0.borrow_mut().stuck.clear();
    fake.0.borrow_mut().adapters.remove(1);
    let problems = restore(&fake, &path).unwrap_err();
    assert_eq!(problems, ["Wi-Fi: the adapter is gone"]);

    fs::write(&path, "not json").unwrap();
    assert_eq!(
        restore(&fake, &path).unwrap_err(),
        ["The DNS backup is damaged."]
    );
}

#[test]
fn a_backup_of_the_original_is_read() {
    let fake = Fake::new(vec![adapter(
        7,
        "Ethernet",
        Ipv4Addr::new(1, 1, 1, 1),
        true,
    )]);
    let path = backup("original");
    // ConvertTo-Json writes one object for one adapter.
    let text = "\u{feff}{\r\n  \"ifIndex\": 7,\r\n  \"name\": \"Ethernet\",\r\n  \"v4\": [\"10.0.0.53\"],\r\n  \"v6\": []\r\n}";
    fs::write(&path, text).unwrap();
    restore(&fake, &path).unwrap();
    assert_eq!(fake.0.borrow().adapters[0].v4, [OWN]);
    // An empty IPv6 list leaves IPv6 alone, as the original does.
    assert_eq!(fake.0.borrow().log.len(), 1);
}

#[test]
fn without_a_backup_only_cloudflare_adapters_are_reset() {
    let fake = Fake::new(vec![
        adapter(1, "Ethernet", Ipv4Addr::new(1, 1, 1, 1), true),
        adapter(2, "Wi-Fi", OWN, true),
    ]);
    restore(&fake, &backup("absent")).unwrap();
    assert_eq!(fake.0.borrow().adapters[0].v4, [DHCP]);
    assert_eq!(fake.0.borrow().adapters[1].v4, [OWN]);
}

const FAILURES: [u32; 7] = [
    0x8004_1002, // not found
    0x8004_100E, // no namespace
    0x8004_1010, // no class
    0x8004_102E, // no method
    0x8004_1003, // access denied
    0x8007_0422, // service disabled
    0x0004_0004, // timed out
];

/// The registry proves that there is no rule of ours, so there is nothing to keep or remove.
#[test]
fn a_pc_that_cannot_list_rules_and_has_none_is_clean() {
    for code in FAILURES {
        let system = Fake::new(vec![]);
        system.0.borrow_mut().broken = Some(code);
        system.0.borrow_mut().stored = Some(false);
        assert_eq!(own_rules(&system).unwrap(), []);
        for _ in 0..2 {
            assert!(remove_rules(&system).unwrap().is_empty());
        }
    }
}

/// A rule that is or may be there is never forgotten, and the reason survives.
#[test]
fn a_rule_that_cannot_be_listed_is_an_error_with_its_code() {
    for (code, stored) in FAILURES
        .into_iter()
        .flat_map(|code| [(code, Some(true)), (code, None)])
    {
        let system = Fake::new(vec![]);
        system.0.borrow_mut().broken = Some(code);
        system.0.borrow_mut().stored = stored;
        for error in [
            own_rules(&system).unwrap_err(),
            remove_rules(&system).unwrap_err(),
            set_rules(&system, &[Service::Discord]).unwrap_err(),
        ] {
            assert_eq!(wmi_cause(&error).unwrap().code, code);
        }
    }
}

#[test]
fn a_rule_that_is_already_gone_or_foreign_is_not_removed() {
    let system = Fake::new(vec![]);
    system.0.borrow_mut().rules = vec![foreign()];
    for _ in 0..2 {
        assert!(remove_rules(&system).unwrap().is_empty());
        assert_eq!(own_rules(&system).unwrap(), []);
    }
    assert_eq!(system.rules().unwrap(), [foreign()]);
}
