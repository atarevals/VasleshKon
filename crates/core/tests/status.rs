use std::net::Ipv4Addr;

use serde_json::Value;
use vk_core::ports::Observer;
use vk_core::services::Service;
use vk_core::status::*;

const EXE: &str = r"C:\Program Files\VasleshKon\VasleshKon-service.exe";
const HOSTS: &str = "127.0.0.1 localhost\r\n# >>> VasleshKon BEGIN (generated automatically - do not edit)\r\n# Services: Discord,Roblox\r\n127.0.0.1\tdiscord.com\r\n# <<< VasleshKon END\r\n";
const CONFIG: &str =
    "mode=auto\r\nservices=Discord,Roblox\r\ndns=auto\r\nbridge=on\r\ntray=on\r\nlog=normal\r\n";
const SERVICE_PID: u32 = 100;
const LEGACY_PID: u32 = 200;
const FOREIGN_PID: u32 = 300;

fn service() -> ProxyService {
    ProxyService {
        path: format!("\"{EXE}\""),
        account: r"NT AUTHORITY\LocalService".into(),
        auto_start: true,
        demand_start: false,
        running: true,
        pid: SERVICE_PID,
    }
}

fn listener(address: &str, pid: u32) -> Listener {
    Listener {
        address: address.parse().unwrap(),
        pid,
    }
}

fn process(name: &str, pid: u32, command_line: &str) -> Process {
    Process {
        name: name.into(),
        pid,
        command_line: Ok(command_line.into()),
    }
}

fn legacy_proxy() -> Process {
    process(
        "powershell",
        LEGACY_PID,
        r#"powershell.exe -File "C:\Tools\VasleshKon-Proxy.ps1" -Mode auto"#,
    )
}

fn rule(display_name: &str) -> DnsRule {
    DnsRule {
        comment: "VasleshKon".into(),
        display_name: display_name.into(),
    }
}

/// Everything readable, nothing installed.
fn fresh() -> Facts {
    Facts {
        expected_exe: EXE.into(),
        service: Ok(None),
        exe_present: Ok(false),
        config: Ok(None),
        hosts: Ok("127.0.0.1 localhost\r\n".into()),
        dns_rules: Ok(vec![]),
        adapters: Ok(vec![]),
        listeners: Ok(vec![]),
        processes: Ok(vec![]),
        windows_services: Ok(vec![]),
        running_drivers: Ok(vec![]),
        legacy_task: Ok(None),
        learned_method: Ok(None),
        setup_journal: Ok(None),
    }
}

/// A healthy install with both routes and both listeners.
fn running() -> Facts {
    Facts {
        service: Ok(Some(service())),
        exe_present: Ok(true),
        config: Ok(Some(CONFIG.into())),
        hosts: Ok(HOSTS.into()),
        dns_rules: Ok(vec![rule("VasleshKon:Discord,Roblox")]),
        listeners: Ok(vec![
            listener("127.0.0.1:443", SERVICE_PID),
            listener("127.0.0.1:44380", SERVICE_PID),
        ]),
        learned_method: Ok(Some("v9:split2\r\n".into())),
        ..fresh()
    }
}

fn json(facts: &Facts, field: &str) -> JsonValue {
    let fields = status_json(facts).unwrap();
    fields
        .into_iter()
        .find(|(name, _)| *name == field)
        .unwrap()
        .1
}

fn text(value: &str) -> JsonValue {
    JsonValue::Text(value.into())
}

#[test]
fn eight_rows_of_healthy_service_hosts_and_rule() {
    for row in 0..8 {
        let (task, hosts, dns) = (row & 4 != 0, row & 2 != 0, row & 1 != 0);
        let mut facts = running();
        if !task {
            facts.service = Ok(None);
        }
        if !hosts {
            facts.hosts = fresh().hosts;
        }
        if !dns {
            facts.dns_rules = Ok(vec![]);
        }
        let expected = match (task, hosts || dns) {
            (true, true) => Phase::Running,
            (false, false) => Phase::NotInstalled,
            _ => Phase::RepairNeeded,
        };
        assert_eq!(evaluate(&facts).phase, expected, "{task} {hosts} {dns}");
        facts.listeners = Ok(vec![]);
        let expected = match expected {
            Phase::Running => Phase::Stopped,
            other => other,
        };
        assert_eq!(
            evaluate(&facts).phase,
            expected,
            "{task} {hosts} {dns} idle"
        );
    }
}

#[test]
fn healthy_install_reports_every_field() {
    let mut facts = running();
    facts.adapters = Ok(vec![Adapter {
        name: "Ethernet 2".into(),
        description: "Realtek PCIe GbE".into(),
        up: true,
        hardware: false,
        ipv4_dns: vec![Ipv4Addr::new(1, 1, 1, 1)],
    }]);
    let status = evaluate(&facts);
    assert_eq!(
        status,
        Status {
            phase: Phase::Running,
            services: vec![Service::Discord, Service::Roblox],
            routes: Routes {
                hosts: true,
                dns_rule: true,
                system_dns_cloudflare: true,
            },
            startup: Startup::Automatic,
            bridge: Some(BridgeState::On),
            applied: Some(AppliedSettings {
                mode: "auto".into(),
                learned_method: "split2".into(),
                dns: "auto".into(),
                bridge: true,
                tray: true,
                manual_connect: false,
                problems_only_log: false,
            }),
            problem: None,
            actions: AvailableActions {
                setup: Some(SetupAction::Repair),
                can_start: false,
                can_stop: true,
                can_remove: true,
                can_fix_discord: true,
            },
            unknown_facts: vec![],
            setup_unfinished: false,
        }
    );
    let services = JsonValue::List(vec!["Discord".into(), "Roblox".into()]);
    let yes = || JsonValue::Bool(true);
    assert_eq!(
        status_json(&facts).unwrap(),
        [
            ("services", services),
            ("hosts", yes()),
            ("dns", yes()),
            ("sysdns", yes()),
            ("proxy", yes()),
            ("portbusy", text("")),
            ("task", yes()),
            ("taskexists", yes()),
            ("taskproblem", text("")),
            ("mode", text("auto")),
            ("learned", text("split2")),
            ("dnspref", text("auto")),
            ("bridge", yes()),
            ("bridgeset", text("on")),
            ("tray", text("on")),
            ("loglevel", text("normal")),
            ("conflicts", JsonValue::List(vec![])),
        ]
    );

    let adapters = facts.adapters.as_mut().unwrap();
    adapters[0].name = "vEthernet (WSL)".into();
    assert!(!evaluate(&facts).routes.system_dns_cloudflare);
}

#[test]
fn manual_connection_requires_both_the_setting_and_demand_start() {
    let mut facts = running();
    facts.config = Ok(Some(format!("{CONFIG}autoconnect=off\r\n")));
    assert_eq!(evaluate(&facts).startup, Startup::NeedsRepair);
    let mut proxy = service();
    proxy.auto_start = false;
    proxy.demand_start = true;
    facts.service = Ok(Some(proxy.clone()));
    let status = evaluate(&facts);
    assert_eq!(status.startup, Startup::Manual);
    assert_eq!(status.phase, Phase::Running);
    assert!(status.applied.unwrap().manual_connect);
    proxy.demand_start = false;
    facts.service = Ok(Some(proxy));
    assert_eq!(evaluate(&facts).startup, Startup::NeedsRepair);
}

#[test]
fn unhealthy_service_needs_repair() {
    let broken: [fn(&mut Facts); 6] = [
        |f| f.service.as_mut().unwrap().as_mut().unwrap().path = r"C:\Other\app.exe".into(),
        |f| f.service.as_mut().unwrap().as_mut().unwrap().path += " --flag",
        |f| f.service.as_mut().unwrap().as_mut().unwrap().account = "LocalSystem".into(),
        |f| f.service.as_mut().unwrap().as_mut().unwrap().auto_start = false,
        |f| f.exe_present = Ok(false),
        |f| f.config = Ok(None),
    ];
    for (i, change) in broken.into_iter().enumerate() {
        let mut facts = running();
        change(&mut facts);
        let status = evaluate(&facts);
        assert_eq!(status.phase, Phase::RepairNeeded, "{i}");
        assert_eq!(status.startup, Startup::NeedsRepair, "{i}");
        assert_eq!(status.actions.setup, Some(SetupAction::Repair), "{i}");
        assert_eq!(json(&facts, "taskproblem"), text("service"), "{i}");
        // A foreign service that owns the port is not our proxy.
        assert_eq!(status.actions.can_stop, i > 1, "{i}");
    }
}

#[test]
fn foreign_listener_is_not_running() {
    let nginx = || process("nginx", FOREIGN_PID, "");
    let mut facts = running();
    facts.listeners = Ok(vec![listener("0.0.0.0:443", FOREIGN_PID)]);
    facts.processes = Ok(vec![nginx()]);
    let status = evaluate(&facts);
    assert_eq!(status.phase, Phase::Stopped);
    assert_eq!(
        status.problem,
        Some(Problem::PortOwner("nginx (PID 300)".into()))
    );
    assert!(status.actions.can_start && !status.actions.can_stop);
    assert_eq!(json(&facts, "portbusy"), text("nginx (PID 300)"));

    let mut facts = fresh();
    facts.listeners = Ok(vec![listener("127.0.0.1:443", FOREIGN_PID)]);
    facts.processes = Ok(vec![nginx()]);
    let status = evaluate(&facts);
    assert_eq!(status.phase, Phase::NotInstalled);
    assert_eq!(status.actions.setup, Some(SetupAction::Install));
    assert!(!status.actions.can_stop && !status.actions.can_remove);

    // Another address does not block us, and our own wildcard listener is not foreign.
    facts.listeners = Ok(vec![listener("192.168.1.2:443", FOREIGN_PID)]);
    assert_eq!(evaluate(&facts).problem, None);
    let mut facts = running();
    facts.listeners = Ok(vec![listener("[::]:443", SERVICE_PID)]);
    assert_eq!(evaluate(&facts).problem, None);
    assert_eq!(evaluate(&facts).phase, Phase::Stopped);
}

#[test]
fn port_owner_names_its_services() {
    let windows_service = |name: &str, display: &str, pid, running| WindowsService {
        name: name.into(),
        display_name: display.into(),
        pid,
        running,
        disabled: false,
    };
    let mut facts = fresh();
    facts.listeners = Ok(vec![listener("0.0.0.0:443", 4)]);
    facts.processes = Ok(vec![process("System", 4, "")]);
    facts.windows_services = Ok(vec![
        windows_service("W3SVC", "World Wide Web Publishing Service", 900, true),
        windows_service("SstpSvc", "SSTP Service", 0, false),
    ]);
    let label = "System (PID 4) · service: World Wide Web Publishing Service";
    assert_eq!(json(&facts, "portbusy"), text(label));

    facts.listeners = Ok(vec![listener("[::]:443", 900)]);
    let label = "unknown process (PID 900) · service: World Wide Web Publishing Service";
    assert_eq!(json(&facts, "portbusy"), text(label));
}

#[test]
fn legacy_task_and_proxy() {
    let mut facts = fresh();
    facts.legacy_task = Ok(Some(
        r#"-File "C:\Tools\VasleshKon-proxy.ps1" -Mode oob2 -X"#.into(),
    ));
    facts.processes = Ok(vec![legacy_proxy()]);
    facts.listeners = Ok(vec![listener("127.0.0.1:443", LEGACY_PID)]);
    let status = evaluate(&facts);
    assert_eq!(status.phase, Phase::RepairNeeded);
    assert_eq!(status.startup, Startup::NeedsRepair);
    assert!(status.actions.can_stop && status.actions.can_remove);
    assert!(!status.actions.can_start);
    assert_eq!(status.applied.unwrap().mode, "oob2");
    assert_eq!(json(&facts, "taskproblem"), text("legacy"));

    // The proxy alone can be stopped, but the headline stays "Not installed".
    facts.legacy_task = Ok(None);
    let status = evaluate(&facts);
    assert_eq!(status.phase, Phase::NotInstalled);
    assert!(status.actions.can_stop && status.actions.can_remove);

    // An installed service is the only owner that counts.
    let mut facts = running();
    facts.processes = Ok(vec![legacy_proxy()]);
    facts.listeners = Ok(vec![listener("127.0.0.1:443", LEGACY_PID)]);
    assert_eq!(evaluate(&facts).phase, Phase::Stopped);
    assert_eq!(evaluate(&facts).problem, None);
}

#[test]
fn bridge_state() {
    let bridge = |config: &str| {
        let mut facts = running();
        facts.config = Ok(Some(config.into()));
        facts.listeners = Ok(vec![listener("127.0.0.1:443", SERVICE_PID)]);
        evaluate(&facts).bridge
    };
    assert_eq!(bridge(CONFIG), Some(BridgeState::Stopped));
    assert_eq!(bridge("services=Roblox"), Some(BridgeState::NotApplicable));
    let off = bridge("services=Discord\nbridge=OFF");
    assert_eq!(off, Some(BridgeState::OffInSettings));
    assert_eq!(evaluate(&fresh()).bridge, Some(BridgeState::NotApplicable));
}

#[test]
fn conflicts_are_unique_and_hide_the_port_owner() {
    let mut facts = running();
    facts.listeners = Ok(vec![listener("127.0.0.1:443", FOREIGN_PID)]);
    facts.processes = Ok(vec![
        process("goodbyedpi", 7, ""),
        process("goodbyedpi", 8, ""),
        process("explorer", 9, ""),
    ]);
    facts.windows_services = Ok(vec![
        WindowsService {
            name: "zap".into(),
            display_name: "Zapret".into(),
            pid: 0,
            running: false,
            disabled: false,
        },
        WindowsService {
            name: "winws1".into(),
            display_name: "winws".into(),
            pid: 0,
            running: false,
            disabled: true,
        },
    ]);
    facts.running_drivers = Ok(vec!["WinDivert14".into(), "tcpip".into()]);
    let names = ["goodbyedpi", "zap", "WinDivert14"].map(String::from);
    let expected = Some(Problem::Conflicts(names.to_vec()));
    assert_eq!(evaluate(&facts).problem, expected);
}

#[test]
fn unreadable_facts_never_claim_a_headline() {
    let mut facts = running();
    facts.config = Err(Unreadable);
    let status = evaluate(&facts);
    assert_eq!(status.phase, Phase::Unknown);
    assert_eq!(status.startup, Startup::Unknown);
    assert_eq!(status.applied, None);
    assert_eq!(status.actions.setup, None);
    assert_eq!(status.unknown_facts, ["config"]);
    assert_eq!(status_json(&facts), Err(Unreadable));

    let mut facts = fresh();
    facts.service = Err(Unreadable);
    assert_eq!(evaluate(&facts).phase, Phase::Unknown);

    // A readable route settles the headline, but the CLI still cannot report the other one.
    let mut facts = running();
    facts.hosts = Err(Unreadable);
    let status = evaluate(&facts);
    assert_eq!(status.phase, Phase::Running);
    assert_eq!(status.unknown_facts, ["hosts"]);
    assert_eq!(status_json(&facts), Err(Unreadable));

    // Side facts are named without hiding a certain headline.
    let mut facts = running();
    facts.adapters = Err(Unreadable);
    facts.processes = Err(Unreadable);
    facts.windows_services = Err(Unreadable);
    facts.running_drivers = Err(Unreadable);
    facts.learned_method = Err(Unreadable);
    let status = evaluate(&facts);
    assert_eq!(status.phase, Phase::Running);
    let names = [
        "adapters",
        "processes",
        "windows_services",
        "running_drivers",
        "learned_method",
    ];
    assert_eq!(status.unknown_facts, names);

    let mut facts = fresh();
    facts.processes = Ok(vec![Process {
        command_line: Err(Unreadable),
        ..legacy_proxy()
    }]);
    assert!(evaluate(&facts).unknown_facts.is_empty());
    facts.listeners = Ok(vec![listener("127.0.0.1:443", LEGACY_PID)]);
    let status = evaluate(&facts);
    assert_eq!(status.unknown_facts, ["processes"]);
    assert!(!status.actions.can_stop);
}

/// Sets one fact to one of its possible values, or makes it unreadable.
/// Returns false when the axis has no such value.
fn set(facts: &mut Facts, axis: usize, value: Option<usize>) -> bool {
    fn pick<T>(target: &mut Fact<T>, value: Option<usize>, values: Vec<T>) -> bool {
        match value {
            None => *target = Err(Unreadable),
            Some(i) => match values.into_iter().nth(i) {
                Some(v) => *target = Ok(v),
                None => return false,
            },
        }
        true
    }
    let stopped = ProxyService {
        running: false,
        pid: 0,
        ..service()
    };
    let foreign = ProxyService {
        path: r"C:\Other\app.exe".into(),
        ..service()
    };
    let owned_by = |pid| vec![listener("127.0.0.1:443", pid)];
    match axis {
        0 => pick(
            &mut facts.service,
            value,
            vec![None, Some(service()), Some(stopped), Some(foreign)],
        ),
        1 => pick(&mut facts.exe_present, value, vec![false, true]),
        2 => pick(&mut facts.config, value, vec![None, Some(CONFIG.into())]),
        3 => pick(&mut facts.hosts, value, vec![String::new(), HOSTS.into()]),
        4 => pick(
            &mut facts.dns_rules,
            value,
            vec![vec![], vec![rule("VasleshKon:Discord")]],
        ),
        5 => pick(
            &mut facts.listeners,
            value,
            vec![vec![], owned_by(SERVICE_PID), owned_by(LEGACY_PID)],
        ),
        6 => pick(
            &mut facts.legacy_task,
            value,
            vec![None, Some(String::new())],
        ),
        7 => pick(
            &mut facts.processes,
            value,
            vec![vec![], vec![legacy_proxy()]],
        ),
        8 => pick(
            &mut facts.setup_journal,
            value,
            vec![None, Some(OPEN_JOURNAL.into())],
        ),
        _ => unreachable!(),
    }
}

const OPEN_JOURNAL: &str = "vasleshkon-journal 1;\nbegin op-1 install service=absent \
     legacy=absent tray=absent program=absent config=absent;\nstep back-up;";

#[test]
fn an_open_setup_needs_repair_whatever_else_works() {
    let journal = |text: &str| Ok(Some(text.to_owned()));
    for mut facts in [running(), fresh()] {
        let closed = evaluate(&facts);
        facts.setup_journal = journal(&format!("{OPEN_JOURNAL}\nclosed;"));
        assert_eq!(evaluate(&facts), closed);

        // A journal that makes no sense also needs a repair.
        for text in [OPEN_JOURNAL, "something else;"] {
            facts.setup_journal = journal(text);
            let status = evaluate(&facts);
            assert_eq!(status.phase, Phase::RepairNeeded);
            assert!(status.setup_unfinished);
            assert_eq!(status.actions.setup, Some(SetupAction::Repair));
            assert!(!status.actions.can_start && !status.actions.can_fix_discord);
            assert_eq!(status.actions.can_stop, closed.actions.can_stop);
        }
        facts.setup_journal = Err(Unreadable);
        assert_eq!(evaluate(&facts).phase, Phase::Unknown);
        assert_eq!(evaluate(&facts).unknown_facts, ["setup_journal"]);
    }
}

/// Every mix of known and unreadable facts: the headline is unknown exactly when
/// the unreadable facts could change it.
#[test]
fn unknown_exactly_when_the_missing_facts_matter() {
    const AXES: usize = 9;

    fn completions(facts: &Facts, unread: &[usize], visit: &mut dyn FnMut(&Facts)) {
        let Some((&axis, rest)) = unread.split_first() else {
            return visit(facts);
        };
        let mut facts = facts.clone();
        for i in 0.. {
            if !set(&mut facts, axis, Some(i)) {
                break;
            }
            completions(&facts, rest, visit);
        }
    }

    fn check(facts: &Facts, axis: usize, unread: &mut Vec<usize>) {
        if axis == AXES {
            let mut possible = Vec::new();
            completions(facts, unread, &mut |f| possible.push(evaluate(f)));
            let status = evaluate(facts);
            let first = &possible[0];
            let same_phase = possible.iter().all(|s| s.phase == first.phase);
            let same_startup = possible.iter().all(|s| s.startup == first.startup);
            let expected = if same_phase {
                first.phase
            } else {
                Phase::Unknown
            };
            assert_eq!(status.phase, expected, "{facts:?}");
            let expected = if same_startup {
                first.startup
            } else {
                Startup::Unknown
            };
            assert_eq!(status.startup, expected, "{facts:?}");
            let actions = &status.actions;
            assert!(!actions.can_start || possible.iter().all(|s| s.actions.can_start));
            assert!(!actions.can_stop || possible.iter().all(|s| s.actions.can_stop));
            assert!(!actions.can_remove || possible.iter().all(|s| s.actions.can_remove));
            return;
        }
        let mut facts = facts.clone();
        for i in 0.. {
            if !set(&mut facts, axis, Some(i)) {
                break;
            }
            check(&facts, axis + 1, unread);
        }
        set(&mut facts, axis, None);
        unread.push(axis);
        check(&facts, axis + 1, unread);
        unread.pop();
    }

    check(&fresh(), 0, &mut Vec::new());
}

#[test]
fn an_observer_can_be_injected() {
    struct Fake;
    impl Observer for Fake {
        fn observe(&self) -> Facts {
            running()
        }
    }
    let observer: &dyn Observer = &Fake;
    assert_eq!(evaluate(&observer.observe()).phase, Phase::Running);
}

fn fixture(name: &str) -> Vec<Value> {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/fixtures/windows");
    let text = std::fs::read_to_string(format!("{dir}/{name}")).unwrap();
    let mut root: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap();
    match root["cases"].take() {
        Value::Array(cases) => cases,
        other => panic!("{name}: {other}"),
    }
}

fn strings(value: &Value) -> Vec<String> {
    let items = value.as_array().unwrap_or_else(|| panic!("{value}"));
    items.iter().map(|v| v.as_str().unwrap().into()).collect()
}

/// Facts that make the original print this `statusjson`.
fn facts_from(status: &Value) -> Facts {
    let flag = |key: &str| status[key].as_bool().unwrap();
    let field = |key: &str| status[key].as_str().unwrap();
    let services = strings(&status["services"]).join(",");
    let mut facts = fresh();
    let mut processes: Vec<Process> = strings(&status["conflicts"])
        .iter()
        .map(|name| process(name, 7, ""))
        .collect();
    let mut pid = SERVICE_PID;
    if flag("taskexists") {
        facts.exe_present = Ok(true);
        facts.service = Ok(Some(ProxyService {
            auto_start: flag("task"),
            demand_start: false,
            ..service()
        }));
    } else {
        pid = LEGACY_PID;
        processes.push(legacy_proxy());
    }
    if !field("mode").is_empty() {
        let options = [
            ("mode", "mode"),
            ("dns", "dnspref"),
            ("bridge", "bridgeset"),
            ("tray", "tray"),
            ("log", "loglevel"),
        ];
        let mut config = format!("services={services}\r\n");
        for (key, source) in options {
            config += &format!("{key}={}\r\n", field(source));
        }
        facts.config = Ok(Some(config));
    }
    if flag("hosts") {
        facts.hosts = Ok(HOSTS.into());
    }
    if flag("dns") {
        facts.dns_rules = Ok(vec![rule("VasleshKon")]);
    }
    if flag("sysdns") {
        facts.adapters = Ok(vec![Adapter {
            name: "Ethernet".into(),
            description: String::new(),
            up: true,
            hardware: true,
            ipv4_dns: vec![Ipv4Addr::new(1, 1, 1, 1)],
        }]);
    }
    let mut listeners = Vec::new();
    if flag("proxy") {
        listeners.push(listener("127.0.0.1:443", pid));
    } else if !field("portbusy").is_empty() {
        processes.push(process(field("portbusy"), FOREIGN_PID, ""));
        listeners.push(listener("127.0.0.1:443", FOREIGN_PID));
    }
    if flag("bridge") {
        listeners.push(listener("127.0.0.1:44380", pid));
    }
    facts.listeners = Ok(listeners);
    facts.processes = Ok(processes);
    facts.learned_method = Ok(Some(format!("v9:{}", field("learned"))));
    facts
}

#[test]
fn matches_the_captured_status_panel() {
    let mut checked = 0;
    for case in fixture("status.json") {
        let name = case["name"].as_str().unwrap();
        let captured = &case["status"];
        // A healthy service always exists. Drafts and the busy state belong to the UI.
        let impossible = captured["task"] == true && captured["taskexists"] == false;
        if impossible || !case["draft"].is_null() || case["busy"] == true {
            continue;
        }
        checked += 1;
        let facts = facts_from(captured);
        let status = evaluate(&facts);

        for (field, value) in status_json(&facts).unwrap() {
            let captured = &captured[field];
            match value {
                JsonValue::Bool(v) => assert_eq!(captured, v, "{name}: {field}"),
                JsonValue::List(mut v) => {
                    let mut captured = strings(captured);
                    captured.sort();
                    v.sort();
                    assert_eq!(v, captured, "{name}: {field}");
                }
                // The panel cases leave the reason empty and use bare program names.
                JsonValue::Text(_) if field == "taskproblem" || field == "portbusy" => {}
                JsonValue::Text(v) => assert_eq!(captured, &v, "{name}: {field}"),
            }
        }

        let headline = match status.phase {
            Phase::Running => "Running",
            Phase::Stopped => "Stopped",
            Phase::RepairNeeded => "Repair needed",
            Phase::NotInstalled => "Not installed",
            Phase::Unknown => "Could not read status",
        };
        assert_eq!(case["headline"], headline, "{name}");
        let startup = match status.startup {
            Startup::Automatic => "Starts automatically",
            Startup::Manual => "Manual",
            Startup::NeedsRepair => "Repair needed",
            Startup::Absent => "-",
            Startup::Unknown => "?",
        };
        assert_eq!(case["details"]["startup"], startup, "{name}");
        let bridge = match status.bridge {
            Some(BridgeState::On) => "On",
            Some(BridgeState::NotApplicable) => "-",
            Some(BridgeState::OffInSettings) => "Off in settings",
            Some(BridgeState::Stopped) => "Stopped",
            None => "?",
        };
        assert_eq!(case["details"]["bridge"], bridge, "{name}");

        let buttons = &case["buttons"];
        let setup = match status.actions.setup {
            Some(SetupAction::Install) => "Install",
            Some(SetupAction::Repair) => "Repair",
            None => "?",
        };
        // "Apply changes" is Repair with an unsaved selection on screen.
        let captured = match buttons["install"]["text"].as_str().unwrap() {
            "Apply changes" => "Repair",
            other => other,
        };
        assert_eq!(captured, setup, "{name}");
        let actions = &status.actions;
        let power = if actions.can_stop { "Stop" } else { "Start" };
        assert_eq!(buttons["power"]["text"], power, "{name}");
        let power = actions.can_stop || actions.can_start;
        assert_eq!(buttons["power"]["enabled"], power, "{name}");
        assert_eq!(
            buttons["uninstall"]["enabled"], actions.can_remove,
            "{name}"
        );
        assert_eq!(
            buttons["fixDiscord"]["enabled"], actions.can_fix_discord,
            "{name}"
        );

        let problem = case["problem"].as_str();
        match &status.problem {
            None => assert_eq!(problem, None, "{name}"),
            Some(Problem::Conflicts(names)) => {
                let start = format!("{} conflicts with", names.join(", "));
                assert!(problem.unwrap().starts_with(&start), "{name}");
            }
            Some(Problem::PortOwner(label)) => {
                let program = label.split(" (PID").next().unwrap();
                let start = format!("{program} is using port 443");
                assert!(problem.unwrap().starts_with(&start), "{name}");
            }
        }
    }
    assert!(checked >= 40, "{checked}");
}

#[test]
fn matches_the_captured_service_lookup() {
    for case in fixture("selection.json") {
        let field = |key: &str| case[key].as_str().unwrap().to_string();
        let present = |text: String| Some(text).filter(|t| !t.is_empty());
        let mut facts = fresh();
        facts.config = Ok(present(field("conf")));
        facts.hosts = Ok(field("hosts"));
        facts.dns_rules = Ok(present(field("dnsRule")).iter().map(|n| rule(n)).collect());
        let expected = JsonValue::List(strings(&case["installed"]));
        assert_eq!(json(&facts, "services"), expected, "{}", case["name"]);
    }
}
