//! The system check on this computer (`vk_core::health`). It only reads, needs no elevation and
//! asks nothing on the network.

use std::time::Duration;

use vk_core::health::{self, Check};
use vk_core::ports::Observer;

use crate::observe::{WindowsObserver, windows_edition};
use crate::{control, dns_policy, setup};

/// For all questions to WMI together. A working one answers within a second.
const LIMIT: Duration = Duration::from_secs(20);

/// Gives `print` each line as it is known. `None` once `print` returns false, which cancels.
pub fn run(
    observer: &WindowsObserver,
    print: &mut dyn FnMut(&str) -> bool,
) -> Option<Vec<Check>> {
    let is_supported = control::windows_version().is_supported();
    let known = health::from_facts(
        &observer.observe(),
        is_supported,
        setup::is_elevated().ok(),
    );
    health::run(known, dns_policy::probes(), LIMIT, print)
}

/// What a report says about this computer.
pub fn about() -> Vec<(&'static str, String)> {
    let (edition, processor) = windows_edition();
    vec![
        ("Windows", edition),
        ("Windows version", control::windows_version().to_string()),
        ("Architecture", processor),
    ]
}

/// Names that say who or where someone is, to be taken out of reports.
pub fn private_names() -> Vec<String> {
    ["USERNAME", "COMPUTERNAME"]
        .iter()
        .filter_map(|name| std::env::var(name).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use vk_core::health::{Report, WMI};

    use super::*;

    /// Reads only. The result depends on the PC, but every question gets an answer.
    #[test]
    fn this_computer_can_be_checked() {
        let observer = WindowsObserver::from_env().unwrap();
        let mut lines = Vec::new();
        let checks = run(&observer, &mut |line| {
            lines.push(line.to_owned());
            true
        });
        let checks = checks.unwrap();
        assert_eq!(checks.iter().filter(|check| check.group == WMI).count(), 5);
        assert!(lines.contains(&"# WMI".to_owned()), "{lines:?}");
        let report = Report {
            about: about(),
            checks,
            failure: None,
        };
        println!("{}", report.masked(&private_names()).text());
    }

    #[test]
    fn the_check_can_be_cancelled() {
        let observer = WindowsObserver::from_env().unwrap();
        assert_eq!(run(&observer, &mut |_| false), None);
    }
}
