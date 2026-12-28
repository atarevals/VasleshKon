use std::net::SocketAddr;

use vk_core::preflight::*;
use vk_core::status::{Facts, Listener, Process, ProxyService, Unreadable, WindowsService};

const WINDOWS_11: Version = Version {
    major: 10,
    minor: 0,
    build: 26200,
    revision: 1,
};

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
        windows_services: Ok(vec![]),
        running_drivers: Ok(vec![]),
        legacy_task: Ok(None),
        learned_method: Ok(None),
        setup_journal: Ok(None),
    }
}

fn process(name: &str, pid: u32) -> Process {
    Process {
        name: name.into(),
        pid,
        command_line: Ok(String::new()),
    }
}

fn service(name: &str, pid: u32) -> WindowsService {
    WindowsService {
        name: name.into(),
        display_name: format!("{name} display"),
        pid,
        running: true,
        disabled: false,
    }
}

fn holding_443(pid: u32, name: &str, services: &[&str]) -> Facts {
    let mut facts = clean();
    facts.listeners = Ok(vec![Listener {
        address: SocketAddr::from(([0, 0, 0, 0], 443)),
        pid,
    }]);
    facts.processes = Ok(vec![process(name, pid)]);
    facts.windows_services = Ok(services.iter().map(|name| service(name, pid)).collect());
    facts
}

fn with_conflicts(programs: &[(&str, u32)]) -> Facts {
    let mut facts = clean();
    facts.processes = Ok(programs
        .iter()
        .map(|&(name, pid)| process(name, pid))
        .collect());
    facts
}

/// Each process started at ten times its id, unless a test says otherwise.
fn started(pid: u32) -> Option<u64> {
    Some(u64::from(pid) * 10)
}

fn install(flags: Flags) -> Preflight {
    Preflight::new(Operation::Install, WINDOWS_11, flags)
}

fn go(check: &mut Preflight, reply: Reply, facts: &Facts) -> (Vec<Line>, Step) {
    check.next(reply, facts, &started).unwrap()
}

fn texts(lines: &[Line]) -> Vec<String> {
    lines
        .iter()
        .map(|line| match line {
            Line::Ok(text) => format!("[+] {text}"),
            Line::Info(text) => format!("[i] {text}"),
            Line::Bad(text) => format!("[!] {text}"),
        })
        .collect()
}

fn refuse_port() -> Step {
    Step::Refuse {
        exit: 4,
        setup_note: Some("Port 443 is busy"),
    }
}

fn asked_port(step: Step) -> PortOwner {
    match step {
        Step::AskPort(owner) => owner,
        other => panic!("expected a port question, got {other:?}"),
    }
}

const NO_PROMPT: Flags = Flags {
    no_prompt: true,
    stop_conflicts: false,
    free_port: false,
};
const STOP_CONFLICTS: Flags = Flags {
    no_prompt: false,
    stop_conflicts: true,
    free_port: false,
};
const FREE_PORT: Flags = Flags {
    no_prompt: true,
    stop_conflicts: false,
    free_port: true,
};

#[test]
fn a_clean_supported_machine_goes_on() {
    let (lines, step) = go(&mut install(Flags::default()), Reply::Begin, &clean());
    assert_eq!(step, Step::Go);
    assert_eq!(texts(&lines), ["[+] No conflicting apps found."]);
}

#[test]
fn old_windows_is_refused_with_3() {
    for (major, build, ok) in [(6, 7601, false), (10, 17762, false), (10, 17763, true)] {
        let windows = Version {
            major,
            build,
            ..WINDOWS_11
        };
        let mut check = Preflight::new(Operation::Install, windows, Flags::default());
        let (lines, step) = go(&mut check, Reply::Begin, &clean());
        let refused = Step::Refuse {
            exit: 3,
            setup_note: None,
        };
        assert_eq!(step, if ok { Step::Go } else { refused }, "{major}.{build}");
        if build == 17762 {
            assert_eq!(
                texts(&lines),
                [
                    "[!] Unsupported Windows version (10.0.17762.1). You need Windows 10 version \
                     1809 or later, or Windows 11."
                ]
            );
        }
    }
}

#[test]
fn conflicts_are_asked_about_and_each_answer_is_followed() {
    let facts = with_conflicts(&[("goodbyedpi", 100), ("goodbyedpi", 101), ("winws", 102)]);
    let answer = |reply| {
        let mut check = install(Flags::default());
        let (lines, step) = go(&mut check, Reply::Begin, &facts);
        assert_eq!(
            texts(&lines),
            [
                "[!] Conflicting software detected: goodbyedpi, winws",
                "[i] These apps interfere with VasleshKon. Uninstall them to prevent future \
                 conflicts.",
            ]
        );
        let Step::AskConflicts(items) = step else {
            panic!("no question: {step:?}");
        };
        assert_eq!(items.len(), 3);
        (go(&mut check, reply, &facts), items)
    };

    assert_eq!(answer(Reply::Cancel).0, (vec![], Step::Cancelled));
    let ((lines, step), _) = answer(Reply::KeepConflicts);
    assert_eq!(step, Step::Go);
    assert_eq!(
        texts(&lines),
        ["[i] No changes made. You may have trouble connecting."]
    );
    let ((_, step), asked) = answer(Reply::StopConflicts);
    assert_eq!(step, Step::StopConflicts(asked));
}

#[test]
fn the_flags_decide_without_a_question() {
    let facts = with_conflicts(&[("zapret", 100)]);
    let (lines, step) = go(&mut install(NO_PROMPT), Reply::Begin, &facts);
    assert_eq!(step, Step::Go);
    assert_eq!(
        texts(&lines)[2],
        "[i] No changes made. You may have trouble connecting."
    );

    let (_, step) = go(&mut install(STOP_CONFLICTS), Reply::Begin, &facts);
    let target = Some(Target::Process {
        pid: 100,
        started: 1000,
    });
    let zapret = Conflict {
        name: "zapret".into(),
        target,
    };
    assert_eq!(step, Step::StopConflicts(vec![zapret]));
}

#[test]
fn services_and_drivers_are_named_for_stopping() {
    let mut facts = clean();
    facts.windows_services = Ok(vec![service("GoodbyeDPI", 0)]);
    facts.running_drivers = Ok(vec!["WinDivert14".into()]);
    let (_, step) = go(&mut install(STOP_CONFLICTS), Reply::Begin, &facts);
    let Step::StopConflicts(items) = step else {
        panic!("{step:?}");
    };
    let targets: Vec<_> = items.into_iter().filter_map(|item| item.target).collect();
    assert_eq!(
        targets,
        [
            Target::Service {
                name: "GoodbyeDPI".into()
            },
            Target::Driver {
                name: "WinDivert14".into()
            },
        ]
    );
}

#[test]
fn one_conflict_that_will_not_stop_is_reported_and_not_asked_about_again() {
    let facts = with_conflicts(&[("goodbyedpi", 100), ("winws", 101), ("zapret", 102)]);
    let mut check = install(Flags::default());
    go(&mut check, Reply::Begin, &facts);
    let (_, step) = go(&mut check, Reply::StopConflicts, &facts);
    let Step::StopConflicts(items) = step else {
        panic!("{step:?}");
    };
    assert_eq!(items[0].stopped(), Line::Ok("Stopped goodbyedpi.".into()));
    assert_eq!(
        items[1].not_stopped("Access is denied."),
        Line::Bad("Could not stop winws: Access is denied.".into())
    );

    // It is still there, and setup carries on as the original did.
    let left = with_conflicts(&[("winws", 101)]);
    let (lines, step) = go(&mut check, Reply::ConflictsStopped, &left);
    assert_eq!((lines, step), (vec![], Step::Go));
}

#[test]
fn a_reused_or_new_process_is_asked_about_and_never_stopped_on_an_old_yes() {
    let facts = with_conflicts(&[("winws", 100)]);
    for (now, started_now) in [
        (with_conflicts(&[("winws", 100)]), 5000),
        (with_conflicts(&[("winws", 100), ("zapret", 101)]), 1000),
    ] {
        let mut check = install(Flags::default());
        go(&mut check, Reply::Begin, &facts);
        let later = |pid| Some(if pid == 100 { started_now } else { 1 });
        let (lines, step) = check.next(Reply::StopConflicts, &now, &later).unwrap();
        assert!(matches!(step, Step::AskConflicts(_)), "{step:?}");
        assert_eq!(lines.len(), 2);
    }
    // One that left on its own only shortens the list.
    let both = with_conflicts(&[("winws", 100), ("zapret", 101)]);
    let mut check = install(Flags::default());
    go(&mut check, Reply::Begin, &both);
    let (_, step) = go(&mut check, Reply::StopConflicts, &facts);
    assert!(
        matches!(&step, Step::StopConflicts(items) if items.len() == 1),
        "{step:?}"
    );
}

#[test]
fn a_program_with_no_start_time_has_no_target() {
    let facts = with_conflicts(&[("winws", 100)]);
    let mut check = install(STOP_CONFLICTS);
    let (_, step) = check.next(Reply::Begin, &facts, &|_| None).unwrap();
    assert!(
        matches!(&step, Step::StopConflicts(items) if items[0].target.is_none()),
        "{step:?}"
    );

    let facts = holding_443(100, "nginx", &[]);
    let (_, step) = install(FREE_PORT)
        .next(Reply::Begin, &facts, &|_| None)
        .unwrap();
    assert_eq!(step, refuse_port());
}

#[test]
fn a_program_on_443_is_closed_only_after_a_yes() {
    let facts = holding_443(100, "nginx", &[]);
    let mut check = install(Flags::default());
    let (lines, step) = go(&mut check, Reply::Begin, &facts);
    assert_eq!(
        texts(&lines)[1],
        "[!] Port 443 is in use by: nginx (PID 100)"
    );
    let owner = asked_port(step);
    assert_eq!(owner.question(), "    Close this program? (Y/N)");
    assert_eq!(
        owner.target,
        Target::Process {
            pid: 100,
            started: 1000
        }
    );
    assert_eq!(
        go(&mut check, Reply::Port(true), &facts).1,
        Step::StopPort(owner.clone())
    );
    assert_eq!(owner.stopped()[0], Line::Ok("Closed nginx.".into()));
    let (lines, step) = go(&mut check, Reply::PortStopped(true), &clean());
    assert_eq!(step, Step::Go);
    assert_eq!(texts(&lines), ["[+] Port 443 is now free."]);
}

#[test]
fn saying_no_refuses_with_4_and_names_the_way_out() {
    let facts = holding_443(100, "nginx", &[]);
    let declined = [
        "[i] VasleshKon can stop it for you.",
        "[i] VasleshKon needs port 443. XAMPP/Apache, IIS, VMware and other local servers may \
         use it.",
    ];
    let mut check = install(Flags::default());
    go(&mut check, Reply::Begin, &facts);
    let (lines, step) = go(&mut check, Reply::Port(false), &facts);
    assert_eq!(
        (texts(&lines), step),
        (declined.map(String::from).into(), refuse_port())
    );

    let (lines, step) = go(&mut install(NO_PROMPT), Reply::Begin, &facts);
    assert_eq!(step, refuse_port());
    assert_eq!(texts(&lines)[2..], declined);

    // Start refuses the same way but has no setup to record.
    let mut start = Preflight::new(Operation::Start, WINDOWS_11, NO_PROMPT);
    let (_, step) = go(&mut start, Reply::Begin, &facts);
    assert_eq!(
        step,
        Step::Refuse {
            exit: 4,
            setup_note: None
        }
    );
}

#[test]
fn a_stop_that_fails_or_leaves_the_port_busy_refuses() {
    let facts = holding_443(100, "nginx", &[]);
    for (stopped, after) in [
        (false, facts.clone()),
        (false, clean()),
        // Someone else took the port. It is never stopped on the old consent.
        (true, holding_443(200, "apache", &[])),
    ] {
        let mut check = install(FREE_PORT);
        let (_, step) = go(&mut check, Reply::Begin, &facts);
        assert!(matches!(step, Step::StopPort(_)), "{step:?}");
        let (lines, step) = go(&mut check, Reply::PortStopped(stopped), &after);
        assert_eq!(texts(&lines), ["[!] Could not free port 443."]);
        assert_eq!(step, refuse_port());
    }
}

#[test]
fn a_changed_port_owner_is_asked_about_again() {
    let facts = holding_443(100, "nginx", &[]);
    let same_id = |_| Some(9999_u64);
    let other = holding_443(200, "apache", &[]);
    for (now, clock) in [
        (&facts, &same_id as &dyn Fn(u32) -> Option<u64>),
        (&other, &started),
    ] {
        let mut check = install(Flags::default());
        let first = asked_port(go(&mut check, Reply::Begin, &facts).1);
        let (lines, step) = check.next(Reply::Port(true), now, clock).unwrap();
        assert_ne!(asked_port(step).target, first.target);
        assert!(texts(&lines)[0].starts_with("[!] Port 443 is in use by: "));
    }
    // The owner left by itself.
    let mut check = install(Flags::default());
    go(&mut check, Reply::Begin, &facts);
    assert_eq!(go(&mut check, Reply::Port(true), &clean()).1, Step::Go);
}

#[test]
fn only_one_identified_service_or_a_standalone_program_can_be_stopped() {
    let shared = [
        holding_443(900, "svchost", &["A", "B"]),
        holding_443(900, "svchost", &[]),
        holding_443(900, "LSASS", &[]),
        holding_443(4, "System", &["W3SVC", "SstpSvc"]),
        holding_443(4, "System", &[]),
    ];
    for facts in shared {
        let (lines, step) = go(&mut install(FREE_PORT), Reply::Begin, &facts);
        assert_eq!(step, refuse_port(), "{:?}", facts.windows_services);
        assert!(texts(&lines)[2].starts_with("[i] This is a shared Windows process."));
    }
    for (pid, name) in [(900, "svchost"), (4, "System")] {
        let facts = holding_443(pid, name, &["W3SVC"]);
        let mut check = install(Flags::default());
        let owner = asked_port(go(&mut check, Reply::Begin, &facts).1);
        assert_eq!(
            owner.target,
            Target::Service {
                name: "W3SVC".into()
            }
        );
        assert_eq!(
            owner.label,
            format!("{name} (PID {pid}) · service: W3SVC display")
        );
        assert_eq!(
            owner.question(),
            "    Stop this service and disable automatic startup? (Y/N)"
        );
        assert_eq!(
            owner.stopped(),
            [Line::Ok(
                "Stopped W3SVC display and disabled automatic startup. You can restart it from \
                 Windows Services."
                    .into()
            )]
        );
    }
}

#[test]
fn unread_facts_never_lead_to_a_stop() {
    let mut facts = holding_443(100, "nginx", &[]);
    facts.windows_services = Err(Unreadable);
    let (_, step) = go(&mut install(FREE_PORT), Reply::Begin, &facts);
    assert_eq!(step, refuse_port(), "it could be a shared service host");

    let mut facts = clean();
    facts.listeners = Err(Unreadable);
    let result = install(FREE_PORT).next(Reply::Begin, &facts, &started);
    assert_eq!(result, Err(Unreadable));
}

#[test]
fn our_own_proxy_does_not_block_itself() {
    let mut facts = holding_443(100, "VasleshKon-service", &[]);
    facts.service = Ok(Some(ProxyService {
        path: facts.expected_exe.clone(),
        account: "LocalService".into(),
        auto_start: true,
        demand_start: false,
        running: true,
        pid: 100,
    }));
    assert_eq!(
        go(&mut install(FREE_PORT), Reply::Begin, &facts).1,
        Step::Go
    );
}

#[test]
fn an_answer_nobody_asked_for_stops_nothing() {
    let facts = holding_443(100, "nginx", &[]);
    for reply in [
        Reply::Port(true),
        Reply::StopConflicts,
        Reply::ConflictsStopped,
        Reply::PortStopped(true),
    ] {
        let (_, step) = go(&mut install(Flags::default()), reply, &facts);
        assert!(matches!(step, Step::AskPort(_)), "{reply:?}: {step:?}");
    }
}
