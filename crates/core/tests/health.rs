use std::net::SocketAddr;
use std::thread::sleep;
use std::time::{Duration, Instant};

use vk_core::health::*;
use vk_core::status::{Facts, Listener, Process, ProxyService, Unreadable, WindowsService};
use vk_core::wmi::WmiError;

const LONG: Duration = Duration::from_secs(60);

fn service(name: &str, running: bool, disabled: bool) -> WindowsService {
    WindowsService {
        name: name.into(),
        display_name: name.into(),
        pid: 0,
        running,
        disabled,
    }
}

/// A healthy PC without VasleshKon.
fn clean() -> Facts {
    Facts {
        expected_exe: r"C:\Program Files\VasleshKon\VasleshKon-service.exe".into(),
        service: Ok(None),
        exe_present: Ok(false),
        config: Ok(None),
        hosts: Ok(String::new()),
        dns_rules: Ok(vec![]),
        adapters: Ok(vec![]),
        listeners: Ok(vec![]),
        processes: Ok(vec![]),
        windows_services: Ok(vec![
            service("Winmgmt", true, false),
            service("Dnscache", true, false),
        ]),
        running_drivers: Ok(vec![]),
        legacy_task: Ok(None),
        learned_method: Ok(None),
        setup_journal: Ok(None),
    }
}

fn status(facts: &Facts, name: &str) -> Status {
    let checks = from_facts(facts, true, Some(false));
    let found = checks.iter().find(|check| check.name == name);
    found.unwrap_or_else(|| panic!("no check {name}")).status
}

fn probe(name: &'static str, run: impl FnOnce() -> Check + Send + 'static) -> Probe {
    Probe {
        group: WMI,
        name,
        run: Box::new(run),
    }
}

fn passes(name: &'static str) -> Probe {
    probe(name, move || Check::new(WMI, name, Status::Pass))
}

#[test]
fn a_clean_pc_has_nothing_to_fix() {
    let checks = from_facts(&clean(), true, Some(true));
    assert!(checks.iter().all(|check| check.status != Status::Fail));
    assert_eq!(status(&clean(), "Port 443"), Status::Pass);
    assert_eq!(status(&clean(), "VasleshKon service"), Status::Skipped);
    // Without administrator rights the rest is still checked.
    assert_eq!(status(&clean(), "Administrator rights"), Status::Skipped);
    assert_eq!(status(&clean(), "WMI service"), Status::Pass);
}

#[test]
fn an_old_windows_is_unsupported() {
    let checks = from_facts(&clean(), false, None);
    assert_eq!(checks[0].status, Status::Unsupported);
    assert_eq!(checks[1].status, Status::Unknown);
}

#[test]
fn windows_services_that_are_off_are_named() {
    let mut facts = clean();
    for (services, wmi, dns) in [
        (vec![], Status::Fail, Status::Warn),
        (
            vec![
                service("winmgmt", false, true),
                service("dnscache", false, true),
            ],
            Status::Fail,
            Status::Warn,
        ),
        (
            vec![
                service("Winmgmt", false, false),
                service("Dnscache", false, false),
            ],
            Status::Warn,
            Status::Warn,
        ),
    ] {
        facts.windows_services = Ok(services);
        assert_eq!(status(&facts, "WMI service"), wmi);
        assert_eq!(status(&facts, "DNS Client service"), dns);
    }
    facts.windows_services = Err(Unreadable);
    assert_eq!(status(&facts, "WMI service"), Status::Unknown);
}

#[test]
fn a_foreign_owner_of_port_443_fails_and_ours_does_not() {
    let mut facts = clean();
    facts.listeners = Ok(vec![Listener {
        address: SocketAddr::from(([0, 0, 0, 0], 443)),
        pid: 7,
    }]);
    facts.processes = Ok(vec![Process {
        name: "nginx".into(),
        pid: 7,
        command_line: Ok(String::new()),
    }]);
    let checks = from_facts(&facts, true, None);
    let port = checks.iter().find(|c| c.name == "Port 443").unwrap();
    assert_eq!(port.status, Status::Fail);
    assert!(port.note.contains("nginx (PID 7)"), "{}", port.note);
    assert!(!port.advice.is_empty());

    facts.service = Ok(Some(ProxyService {
        path: facts.expected_exe.clone(),
        account: r"NT AUTHORITY\LocalService".into(),
        auto_start: true,
        demand_start: false,
        running: true,
        pid: 7,
    }));
    assert_eq!(status(&facts, "Port 443"), Status::Pass);
    assert_eq!(status(&facts, "VasleshKon service"), Status::Pass);
}

#[test]
fn an_interrupted_setup_is_a_failure_with_advice() {
    let mut facts = clean();
    facts.setup_journal = Ok(Some("nonsense;".into()));
    let checks = from_facts(&facts, true, None);
    let state = checks.iter().find(|c| c.name == "Installation").unwrap();
    assert_eq!(state.status, Status::Fail);
    assert!(state.advice.contains("Repair"));
}

#[test]
fn what_cannot_be_read_is_unknown_and_not_missing() {
    let mut facts = clean();
    facts.hosts = Err(Unreadable);
    facts.dns_rules = Err(Unreadable);
    facts.listeners = Err(Unreadable);
    facts.service = Err(Unreadable);
    facts.adapters = Err(Unreadable);
    for name in [
        "Hosts entries",
        "DNS rule",
        "Port 443",
        "VasleshKon service",
        "Network adapters",
    ] {
        assert_eq!(status(&facts, name), Status::Unknown, "{name}");
    }
}

/// One that breaks and one that hangs cost the others nothing.
#[test]
fn checks_do_not_depend_on_each_other() {
    let start = Instant::now();
    let checks = run(
        vec![],
        vec![
            probe("breaks", || panic!("a provider broke")),
            probe("hangs", || {
                sleep(LONG);
                unreachable!()
            }),
            passes("works"),
        ],
        Duration::from_millis(500),
        &mut |_| true,
    )
    .unwrap();
    let found: Vec<_> = checks.iter().map(|c| (c.name, c.status)).collect();
    assert_eq!(
        found,
        [
            ("breaks", Status::Unknown),
            ("hangs", Status::Unknown),
            ("works", Status::Pass),
        ]
    );
    assert!(start.elapsed() < LONG / 2);
}

#[test]
fn a_cancelled_check_ends_at_once() {
    let mut printed = 0;
    let result = run(vec![], vec![passes("a"), passes("b")], LONG, &mut |_| {
        printed += 1;
        printed < 2
    });
    assert_eq!((result, printed), (None, 2));
}

fn report() -> Report {
    let failed = Check {
        error: Some(WmiError {
            code: 0x8004_1002,
            operation: "read the class",
            class: "PS_DnsClientNrptRule".into(),
            ..WmiError::default()
        }),
        ..Check::new(WMI, "DNS rule provider", Status::Unsupported)
            .note("Asked by Someone on MY-PC.")
            .advice("Use hosts entries.")
    };
    let same = Check::new(WMI, "DNS rules can be read", Status::Unsupported)
        .advice("Use hosts entries.");
    Report {
        about: vec![("VasleshKon", "3.0.0".into())],
        checks: vec![failed, same, Check::new(NETWORK, "Port 443", Status::Pass)],
        failure: Some(LastFailure {
            operation: "Setup".into(),
            code: "ERROR_CODE_WINDOWS_COMPONENT".into(),
            detail: r"C:\Users\Someone\x, 192.168.1.20, 00-1A-2B-3C-4D-5E, S-1-5-21-1-2-3-1001, {0f8fad5b-d9cb-469f-a165-70867728950e}"
                .into(),
        }),
    }
}

#[test]
fn a_report_has_the_checks_the_details_the_last_failure_and_the_advice() {
    let text = report().text();
    for part in [
        "VasleshKon: 3.0.0\r\n",
        "[UNSUPPORTED] DNS rule provider - Asked by",
        "[PASS] Port 443\r\n",
        "# Details: DNS rule provider\r\n",
        "HRESULT: 0x80041002\r\n",
        "Symbol: WBEM_E_NOT_FOUND\r\n",
        "Setup: ERROR_CODE_WINDOWS_COMPONENT\r\n",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }
    assert_eq!(text.matches("Use hosts entries.").count(), 1);
    let empty = Report::default().text();
    assert!(empty.contains("No system check has run."), "{empty}");
}

#[test]
fn a_masked_report_names_nobody() {
    let names = ["Someone".to_owned(), "MY-PC".to_owned(), String::new()];
    let text = report().masked(&names).text();
    for private in [
        "Someone",
        "MY-PC",
        "192.168.1.20",
        "00-1A-2B",
        "S-1-5-21",
        "0f8fad5b",
    ] {
        assert!(!text.contains(private), "{private}: {text}");
    }
    assert!(text.contains("PS_DnsClientNrptRule") && text.contains("0x80041002"));
}
