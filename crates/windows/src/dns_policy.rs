//! The DNS rule for the selected services (B-007) and the optional Cloudflare system DNS
//! (B-011). `System` is what both need from Windows; `Windows` is the real one.

use std::fs;
use std::io::{self, ErrorKind};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::Path;
use std::thread;
use std::time::Duration;

use serde_json::{Map, Value};
use vk_core::services::Service;
use vk_core::status::is_active_adapter;

pub use crate::dns_windows::{Windows, probes, wmi_cause};

/// Where the rule sends the selected names: the local DNS listener.
pub const RULE_SERVER: Ipv4Addr = Ipv4Addr::new(127, 53, 53, 53);
/// Marks the rule as ours, here and in the original.
const COMMENT: &str = "VasleshKon";
const CLOUDFLARE_V4: [Ipv4Addr; 2] = [Ipv4Addr::new(1, 1, 1, 1), Ipv4Addr::new(1, 0, 0, 1)];
const CLOUDFLARE_V6: [Ipv6Addr; 2] = [
    Ipv6Addr::new(0x2606, 0x4700, 0x4700, 0, 0, 0, 0, 0x1111),
    Ipv6Addr::new(0x2606, 0x4700, 0x4700, 0, 0, 0, 0, 0x1001),
];
const DOH_TEMPLATE: &str = "https://cloudflare-dns.com/dns-query";
const CHECK_NAMES: [&str; 2] = ["cloudflare.com", "google.com"];

/// A rule of the Name Resolution Policy Table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    /// The name Windows gave the rule. Empty for a rule still to be added.
    pub name: String,
    pub comment: String,
    pub display_name: String,
    pub namespaces: Vec<String>,
    pub servers: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Adapter {
    pub index: u32,
    /// The interface GUID in braces.
    pub id: String,
    pub name: String,
    pub description: String,
    pub up: bool,
    pub hardware: bool,
    /// The servers in use, whether configured or given by the network.
    pub v4: Vec<Ipv4Addr>,
    pub v6: Vec<Ipv6Addr>,
    /// Whether the servers of that family were set by hand.
    pub static_v4: bool,
    pub static_v6: bool,
    /// Has an IPv6 address that reaches beyond this link.
    pub global_v6: bool,
}

/// What the rules need from Windows.
pub trait System {
    fn rules(&self) -> io::Result<Vec<Rule>>;
    /// Whether the place where Windows keeps the rules holds one of ours. Needs no WMI.
    fn has_stored_rule(&self) -> io::Result<bool>;
    fn add_rule(&self, rule: &Rule) -> io::Result<()>;
    fn remove_rule(&self, name: &str) -> io::Result<()>;
    fn adapters(&self) -> io::Result<Vec<Adapter>>;
    /// Sets the servers of one family by hand. None returns the adapter to automatic: Windows then
    /// resets both families, so reset before setting.
    fn set_servers(&self, adapter: &str, v6: bool, servers: &[IpAddr]) -> io::Result<()>;
    /// Tells Windows the DNS over HTTPS address of a server. Fails before Windows 11.
    fn register_doh(&self, server: IpAddr, template: &str) -> io::Result<()>;
    fn flush(&self) -> io::Result<()>;
    /// The addresses of a name through the system resolver.
    fn resolve(&self, name: &str) -> Vec<IpAddr>;
    fn pause(&self) {
        thread::sleep(Duration::from_millis(500));
    }
}

pub(crate) fn is_own_comment(comment: &str) -> bool {
    comment.eq_ignore_ascii_case(COMMENT)
}

/// Our own rules. DNS rules are a second route beside the hosts entries, and some PCs have no WMI
/// class for them. If the rules cannot be listed, but Windows provably keeps none of ours, there
/// are none. Any doubt is an error, because a rule of ours must not be forgotten.
pub fn own_rules(system: &dyn System) -> io::Result<Vec<Rule>> {
    let mut rules = match system.rules() {
        Err(error) => match system.has_stored_rule() {
            Ok(false) => return Ok(Vec::new()),
            _ => return Err(error),
        },
        Ok(rules) => rules,
    };
    rules.retain(|rule| is_own_comment(&rule.comment));
    Ok(rules)
}

/// The one rule for these services, as the original writes it.
pub fn rule_for(services: &[Service]) -> Rule {
    let namespaces = services
        .iter()
        .flat_map(|service| service.zones())
        .flat_map(|zone| [(*zone).to_owned(), format!(".{zone}")])
        .chain(
            services
                .iter()
                .flat_map(|s| s.exact_names())
                .map(|name| (*name).to_owned()),
        )
        .collect();
    let names: Vec<_> = services.iter().map(|service| service.name()).collect();
    Rule {
        name: String::new(),
        comment: COMMENT.to_owned(),
        display_name: format!("{COMMENT}:{}", names.join(",")),
        namespaces,
        servers: vec![RULE_SERVER.to_string()],
    }
}

/// Removes every rule of ours and no other. Returns the names of those still there.
pub fn remove_rules(system: &dyn System) -> io::Result<Vec<String>> {
    for rule in own_rules(system)? {
        // What could not be removed is found again below.
        let _ = system.remove_rule(&rule.name);
    }
    let left = own_rules(system)?;
    Ok(left.into_iter().map(|rule| rule.name).collect())
}

/// Replaces whatever rules of ours there are with the one for `services`.
pub fn set_rules(system: &dyn System, services: &[Service]) -> io::Result<()> {
    let left = remove_rules(system)?;
    if !left.is_empty() {
        return Err(io::Error::other(format!(
            "An older DNS rule could not be removed: {}",
            left.join(", ")
        )));
    }
    system.add_rule(&rule_for(services))
}

/// Whether the rule answers: a name under the first zone, absent from hosts, has to resolve to
/// this computer. `number` should be random, so that no cache holds the name.
pub fn test_rules(system: &dyn System, services: &[Service], number: u32) -> bool {
    let Some(zone) = services.first().and_then(|service| service.zones().first()) else {
        return false;
    };
    let name = format!("{COMMENT}-{number}.{zone}");
    for _ in 0..6 {
        if system
            .resolve(&name)
            .contains(&IpAddr::V4(Ipv4Addr::LOCALHOST))
        {
            return true;
        }
        system.pause();
        let _ = system.flush();
    }
    false
}

/// The adapters that system DNS changes apply to.
pub fn active(adapter: &Adapter) -> bool {
    is_active_adapter(
        adapter.up,
        adapter.hardware,
        &adapter.name,
        &adapter.description,
    )
}

fn active_adapters(system: &dyn System) -> io::Result<Vec<Adapter>> {
    let adapters = system.adapters()?;
    Ok(adapters.into_iter().filter(active).collect())
}

/// What `set_cloudflare` did.
#[derive(Debug, PartialEq, Eq)]
pub enum Cloudflare {
    NoAdapter,
    Set {
        /// Windows was told about encrypted DNS.
        doh: bool,
        /// Adapters that kept their settings, with the reason.
        failed: Vec<String>,
    },
    /// Nothing resolved afterwards, so the earlier settings were put back, except these.
    NotAnswering {
        unrestored: Vec<String>,
    },
}

/// One adapter as it was before the change.
#[derive(Debug)]
struct Saved {
    index: u32,
    name: String,
    v4: Vec<IpAddr>,
    v6: Vec<IpAddr>,
    /// `None` in a backup of the original, which does not say.
    static_v4: Option<bool>,
    static_v6: Option<bool>,
}

/// Points the active adapters at Cloudflare. `backup` keeps what they had, and is written only
/// if it does not exist: an earlier one still holds the real settings.
pub fn set_cloudflare(system: &dyn System, backup: &Path) -> io::Result<Cloudflare> {
    let adapters = active_adapters(system)?;
    if adapters.is_empty() {
        return Ok(Cloudflare::NoAdapter);
    }
    if !backup.try_exists()? {
        // Without a backup nothing is changed.
        fs::write(backup, backup_text(&adapters))?;
    }
    let servers = CLOUDFLARE_V4
        .map(IpAddr::V4)
        .into_iter()
        .chain(CLOUDFLARE_V6.map(IpAddr::V6));
    let mut doh = false;
    for server in servers {
        doh |= system.register_doh(server, DOH_TEMPLATE).is_ok();
    }

    let mut failed = Vec::new();
    for adapter in &adapters {
        let set = system
            .set_servers(&adapter.id, false, &CLOUDFLARE_V4.map(IpAddr::V4))
            .and_then(|()| match adapter.global_v6 {
                true => system.set_servers(&adapter.id, true, &CLOUDFLARE_V6.map(IpAddr::V6)),
                false => Ok(()),
            });
        if let Err(error) = set {
            failed.push(format!("{}: {error}", adapter.name));
        }
    }
    let _ = system.flush();

    for _ in 0..2 {
        if CHECK_NAMES
            .iter()
            .any(|name| !system.resolve(name).is_empty())
        {
            return Ok(Cloudflare::Set { doh, failed });
        }
        system.pause();
    }
    let unrestored = restore(system, backup).err().unwrap_or_default();
    Ok(Cloudflare::NotAnswering { unrestored })
}

/// Puts the earlier settings back. Without a backup, adapters that use Cloudflare return to
/// automatic. Anything not restored is an error that names it, and keeps the backup.
pub fn restore(system: &dyn System, backup: &Path) -> Result<(), Vec<String>> {
    let problems = match fs::read(backup) {
        Ok(bytes) => restore_saved(system, &bytes),
        Err(error) if error.kind() == ErrorKind::NotFound => reset_cloudflare(system),
        Err(error) => vec![format!("The DNS backup could not be read: {error}")],
    };
    let _ = system.flush();
    if !problems.is_empty() {
        return Err(problems);
    }
    match fs::remove_file(backup) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(vec![format!(
            "The DNS backup could not be removed: {error}"
        )]),
        _ => Ok(()),
    }
}

fn reset_cloudflare(system: &dyn System) -> Vec<String> {
    let adapters = match active_adapters(system) {
        Ok(adapters) => adapters,
        Err(error) => return vec![format!("The network adapters could not be read: {error}")],
    };
    let mut problems = Vec::new();
    for adapter in adapters {
        if !adapter.v4.contains(&CLOUDFLARE_V4[0]) {
            continue;
        }
        for v6 in [false, true] {
            if let Err(error) = system.set_servers(&adapter.id, v6, &[]) {
                problems.push(format!("{}: {error}", adapter.name));
            }
        }
    }
    problems
}

fn restore_saved(system: &dyn System, bytes: &[u8]) -> Vec<String> {
    let Some(saved) = parse_backup(bytes) else {
        return vec!["The DNS backup is damaged.".to_owned()];
    };
    let adapters = match system.adapters() {
        Ok(adapters) => adapters,
        Err(error) => return vec![format!("The network adapters could not be read: {error}")],
    };
    let mut problems = Vec::new();
    // What each family of each adapter has to show afterwards.
    let mut expected: Vec<(String, String, bool, Vec<IpAddr>)> = Vec::new();
    for item in saved {
        // An index may belong to another adapter by now, so the name has to agree.
        let found = adapters
            .iter()
            .find(|a| a.index == item.index && a.name == item.name)
            .or_else(|| adapters.iter().find(|a| a.name == item.name));
        let Some(adapter) = found else {
            problems.push(format!("{}: the adapter is gone", item.name));
            continue;
        };
        let cloudflare_v6 = adapter.v6.iter().any(|a| CLOUDFLARE_V6.contains(a));
        let mut targets = Vec::new();
        for (v6, servers, was_static) in [
            (false, item.v4, item.static_v4),
            (true, item.v6, item.static_v6),
        ] {
            let target = match was_static {
                Some(false) => Vec::new(),
                _ if !servers.is_empty() => servers,
                // The original leaves these alone, unless that would keep Cloudflare.
                _ if v6 && !cloudflare_v6 => continue,
                _ => Vec::new(),
            };
            targets.push((v6, target));
        }
        // A reset clears both families, so it must not follow a set.
        targets.sort_by_key(|(_, target)| !target.is_empty());
        for (v6, target) in targets {
            if let Err(error) = system.set_servers(&adapter.id, v6, &target) {
                problems.push(format!("{}: {error}", adapter.name));
            }
            expected.push((adapter.id.clone(), adapter.name.clone(), v6, target));
        }
    }

    match system.adapters() {
        Ok(now) => {
            for (id, name, v6, servers) in expected {
                let restored = now.iter().find(|a| a.id == id).is_some_and(|a| {
                    let (by_hand, current): (bool, Vec<IpAddr>) = match v6 {
                        true => (a.static_v6, a.v6.iter().copied().map(IpAddr::V6).collect()),
                        false => (a.static_v4, a.v4.iter().copied().map(IpAddr::V4).collect()),
                    };
                    match servers.is_empty() {
                        true => !by_hand,
                        false => by_hand && current == servers,
                    }
                });
                let family = if v6 { "IPv6" } else { "IPv4" };
                if !restored {
                    problems.push(format!("{name}: {family} DNS differs from the backup"));
                }
            }
        }
        Err(error) => problems.push(format!("The result could not be checked: {error}")),
    }
    problems.dedup();
    problems
}

/// The original's JSON: one object for one adapter, else an array. The `static` fields are
/// extra and the original ignores them.
fn backup_text(adapters: &[Adapter]) -> String {
    let addresses = |list: Vec<String>| Value::from(list);
    let items: Vec<Value> = adapters
        .iter()
        .map(|adapter| {
            let mut item = Map::new();
            item.insert("ifIndex".into(), adapter.index.into());
            item.insert("name".into(), adapter.name.clone().into());
            let v4 = adapter.v4.iter().map(Ipv4Addr::to_string).collect();
            let v6 = adapter.v6.iter().map(Ipv6Addr::to_string).collect();
            item.insert("v4".into(), addresses(v4));
            item.insert("v6".into(), addresses(v6));
            item.insert("static4".into(), adapter.static_v4.into());
            item.insert("static6".into(), adapter.static_v6.into());
            Value::Object(item)
        })
        .collect();
    match <[Value; 1]>::try_from(items) {
        Ok([only]) => only.to_string(),
        Err(items) => Value::from(items).to_string(),
    }
}

fn parse_backup(bytes: &[u8]) -> Option<Vec<Saved>> {
    let text = std::str::from_utf8(bytes).ok()?;
    let root: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let items = match root {
        Value::Array(items) => items,
        item @ Value::Object(_) => vec![item],
        _ => return None,
    };
    items
        .iter()
        .map(|item| {
            // PowerShell may write one address as a string and none as null.
            let list = |key: &str, v6: bool| -> Option<Vec<IpAddr>> {
                let values = match &item[key] {
                    Value::Null => Vec::new(),
                    Value::Array(values) => values.clone(),
                    value => vec![value.clone()],
                };
                values
                    .iter()
                    .filter(|value| value.as_str() != Some(""))
                    .map(|value| {
                        let address: IpAddr = value.as_str()?.split('%').next()?.parse().ok()?;
                        (address.is_ipv6() == v6).then_some(address)
                    })
                    .collect()
            };
            Some(Saved {
                index: item["ifIndex"].as_u64()?.try_into().ok()?,
                name: item["name"].as_str()?.to_owned(),
                v4: list("v4", false)?,
                v6: list("v6", true)?,
                static_v4: item["static4"].as_bool(),
                static_v6: item["static6"].as_bool(),
            })
        })
        .collect()
}
