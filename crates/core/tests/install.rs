//! Runs every operation against a small model of Windows and breaks it everywhere.

use vk_core::install::*;
use vk_core::status::{Facts, ProxyService, Unreadable};

/// Which version of something is in place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Version {
    None,
    Old,
    New,
}

/// What matters about the machine. `Clone` stands for the backup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct World {
    program: Version,
    config: Version,
    service: Earlier,
    legacy: Earlier,
    tray: Earlier,
    hosts: Version,
    dns: Version,
    profiles: Version,
    app: Version,
}

const FRESH: World = World {
    program: Version::None,
    config: Version::None,
    service: Earlier::Absent,
    legacy: Earlier::Absent,
    tray: Earlier::Absent,
    hosts: Version::None,
    dns: Version::None,
    profiles: Version::None,
    app: Version::None,
};

const INSTALLED: World = World {
    program: Version::Old,
    config: Version::Old,
    service: Earlier::Running,
    legacy: Earlier::Absent,
    tray: Earlier::Running,
    hosts: Version::Old,
    dns: Version::Old,
    profiles: Version::Old,
    app: Version::Old,
};

/// Every state a user may start from.
fn starts() -> Vec<World> {
    vec![
        FRESH,
        INSTALLED,
        // Stopped by the user, with one route.
        World {
            service: Earlier::Stopped,
            tray: Earlier::Stopped,
            dns: Version::None,
            ..INSTALLED
        },
        // The scheduled task of an older version.
        World {
            legacy: Earlier::Running,
            hosts: Version::Old,
            ..FRESH
        },
        // Damaged: routes without a service, and a service without routes.
        World {
            hosts: Version::Old,
            ..FRESH
        },
        World {
            hosts: Version::None,
            dns: Version::None,
            ..INSTALLED
        },
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fault {
    /// Nothing happened and the action reports a failure.
    Before,
    /// It happened, but the action reports a failure.
    After,
    /// The power goes before or after it happened.
    CrashBefore,
    CrashAfter,
}

const FAULTS: [Fault; 4] = [
    Fault::Before,
    Fault::After,
    Fault::CrashBefore,
    Fault::CrashAfter,
];

struct Machine {
    kind: Kind,
    world: World,
    start: World,
    backup: Option<World>,
    staged: bool,
    journal: String,
    actions: Vec<Action>,
    /// Stopping the service is refused for this many more actions, as while it starts.
    refuses_stop: usize,
    /// For how many actions a service refuses to stop once it was started.
    start_takes: usize,
}

impl Machine {
    fn new(kind: Kind, start: World) -> Self {
        Self {
            kind,
            world: start,
            start,
            backup: None,
            staged: false,
            journal: String::new(),
            actions: Vec::new(),
            refuses_stop: 0,
            start_takes: 0,
        }
    }

    fn before(&self) -> Before {
        Before {
            service: self.world.service,
            legacy: self.world.legacy,
            tray: self.world.tray,
            program: self.world.program != Version::None,
            config: self.world.config != Version::None,
        }
    }

    fn is_busy(&self) -> bool {
        let World {
            service,
            legacy,
            tray,
            ..
        } = self.world;
        [service, legacy, tray].contains(&Earlier::Running)
    }

    /// False if Windows would refuse it in this state.
    fn act(&mut self, action: &Action) -> bool {
        let stop = |earlier: &mut Earlier| {
            if *earlier == Earlier::Running {
                *earlier = Earlier::Stopped;
            }
        };
        let busy = self.is_busy();
        self.refuses_stop = self.refuses_stop.saturating_sub(1);
        let world = &mut self.world;
        match action {
            Action::Begin(text) => self.journal = text.clone(),
            Action::Append(line) => self.journal.push_str(line),
            Action::Discard => {
                self.backup = None;
                self.staged = false;
            }
            Action::Do(step) => match step {
                Step::BackUp => self.backup = Some(*world),
                Step::Stage => self.staged = true,
                Step::StopOwner => {
                    // The tray goes first, so a service that refuses leaves it stopped.
                    stop(&mut world.tray);
                    if world.service == Earlier::Running && self.refuses_stop > 0 {
                        return false;
                    }
                    stop(&mut world.service);
                    stop(&mut world.legacy);
                }
                Step::ReplaceProgram if busy || !self.staged => return false,
                Step::ReplaceProgram => world.program = Version::New,
                Step::WriteConfig => world.config = Version::New,
                Step::Register if world.service == Earlier::Absent => {
                    world.service = Earlier::Stopped;
                }
                Step::Register | Step::ConfirmReady => {}
                Step::StartService => {
                    if world.service == Earlier::Absent || world.program == Version::None {
                        return false;
                    }
                    world.service = Earlier::Running;
                }
                Step::RouteHosts => world.hosts = Version::New,
                Step::RouteDns => world.dns = Version::New,
                Step::InstallApp => world.app = Version::New,
                Step::RetireLegacy => world.legacy = Earlier::Absent,
                Step::SetTray => world.tray = Earlier::Running,
                Step::SetProfiles => world.profiles = Version::New,
                Step::DetachDns => world.dns = Version::None,
                Step::DetachHosts => world.hosts = Version::None,
                Step::RestoreSystemDns => {}
                Step::ClearProfiles => world.profiles = Version::None,
                Step::RemoveTasks => {
                    world.legacy = Earlier::Absent;
                    world.tray = Earlier::Absent;
                }
                Step::DeleteService => world.service = Earlier::Absent,
                Step::DeleteFiles if busy => return false,
                Step::DeleteFiles => {
                    world.program = Version::None;
                    world.config = Version::None;
                    world.app = Version::None;
                }
            },
            Action::Undo(step) => {
                let old = self.backup.expect("the backup is needed until the end");
                match step {
                    Step::Stage => self.staged = false,
                    Step::StopOwner => {
                        if old.service == Earlier::Running && world.service != old.service {
                            self.refuses_stop = self.start_takes;
                        }
                        world.service = old.service;
                        world.legacy = old.legacy;
                        world.tray = old.tray;
                    }
                    Step::ReplaceProgram if world.program == old.program => {}
                    Step::ReplaceProgram if busy => return false,
                    Step::ReplaceProgram => world.program = old.program,
                    Step::WriteConfig => world.config = old.config,
                    Step::Register if old.service == Earlier::Absent => {
                        world.service = Earlier::Absent;
                    }
                    Step::Register => {}
                    Step::RouteHosts | Step::DetachHosts => world.hosts = old.hosts,
                    Step::RouteDns | Step::DetachDns => world.dns = old.dns,
                    other => panic!("{other:?} cannot be undone"),
                }
            }
            Action::Check(_) | Action::Finish(_) => {}
        }
        true
    }

    /// A write that fails can still leave a part of its line.
    fn tear(&mut self, action: &Action) {
        if let Action::Append(line) = action {
            self.journal.push_str(&line[..line.len() / 2]);
        }
    }

    /// What must hold at every moment, whatever fails.
    fn check_routes(&self) {
        let World {
            program,
            service,
            hosts,
            dns,
            ..
        } = self.world;
        let serving = service == Earlier::Running;
        if [hosts, dns].contains(&Version::New) {
            assert!(
                serving && program == Version::New,
                "a new route without the new service: {:?}\n{:#?}",
                self.world,
                self.actions
            );
        }
        if self.kind == Kind::Remove && self.start.service == Earlier::Running && !serving {
            assert_eq!(
                [hosts, dns],
                [Version::None; 2],
                "removing stopped the service before the routes: {:#?}",
                self.actions
            );
        }
    }

    /// Runs to the end. `None` after a crash. `fault` hits the action with that number.
    fn run(&mut self, mut run: Run, fault: Option<(usize, Fault)>) -> Option<Outcome> {
        let mut event = Event::Ok;
        for number in 0..200 {
            let action = run.next(event);
            self.actions.push(action.clone());
            if let Action::Finish(outcome) = action {
                return Some(outcome);
            }
            let fault = fault.filter(|(at, _)| *at == number).map(|(_, f)| f);
            let done = match fault {
                Some(Fault::Before) => {
                    self.tear(&action);
                    false
                }
                Some(Fault::CrashBefore) => {
                    self.tear(&action);
                    return None;
                }
                _ => self.act(&action),
            };
            self.check_routes();
            match fault {
                Some(Fault::CrashAfter) => return None,
                Some(Fault::After) => event = Event::Failed,
                _ if !done => event = Event::Failed,
                _ if action == Action::Check(Check::Owner) => {
                    event = Event::Observed(self.before());
                }
                _ => event = Event::Ok,
            }
        }
        panic!("never finishes: {:#?}", self.actions);
    }

    /// Starts again, undisturbed, until the journal is closed.
    fn restart(&mut self) -> Option<Outcome> {
        let mut last = None;
        for _ in 0..3 {
            let Some(next) = Run::resume(&self.journal).unwrap() else {
                return last;
            };
            let outcome = self.run(next, None).unwrap();
            self.check_outcome(&outcome);
            last = Some(outcome);
        }
        panic!("never closed: {:?} {}", self.world, self.journal);
    }

    fn is_old(&self) -> bool {
        self.world == self.start
    }

    fn is_new(&self) -> bool {
        let w = &self.world;
        match self.kind {
            Kind::Install => {
                w.program == Version::New
                    && w.config == Version::New
                    && w.service == Earlier::Running
                    && (w.hosts == Version::New || w.dns == Version::New)
            }
            Kind::Remove => {
                w.service == Earlier::Absent
                    && [w.program, w.config, w.hosts, w.dns, w.app] == [Version::None; 5]
            }
        }
    }

    /// The outcome has to tell the truth.
    fn check_outcome(&self, outcome: &Outcome) {
        let context = || format!("{outcome:?}\n{:?}\n{:#?}", self.world, self.actions);
        match outcome {
            Outcome::Done { warnings } => {
                assert!(self.is_new(), "{}", context());
                let is_missing = self.kind == Kind::Install && self.world.app != Version::New;
                assert!(
                    !is_missing || warnings.contains(&Step::InstallApp),
                    "{}",
                    context()
                );
            }
            Outcome::RolledBack(_) | Outcome::Refused(_) => {
                assert!(self.is_old(), "{}", context());
            }
            Outcome::Unfinished(_) => {
                assert!(Run::resume(&self.journal).unwrap().is_some());
            }
        }
        if !matches!(outcome, Outcome::Unfinished(_)) {
            assert!(
                Run::resume(&self.journal).unwrap().is_none() || self.is_new() || self.is_old()
            );
        }
    }
}

const KINDS: [Kind; 2] = [Kind::Install, Kind::Remove];

fn run(kind: Kind) -> Run {
    Run::new("op-1", kind)
}

fn action_count(kind: Kind, start: World) -> usize {
    let mut machine = Machine::new(kind, start);
    machine.run(run(kind), None);
    machine.actions.len()
}

#[test]
fn without_faults_every_start_leads_to_the_new_state() {
    for kind in KINDS {
        for start in starts() {
            let mut machine = Machine::new(kind, start);
            let outcome = machine.run(run(kind), None).unwrap();
            assert_eq!(outcome, Outcome::Done { warnings: vec![] }, "{start:?}");
            assert_eq!(outcome.exit_code(), 0);
            assert!(machine.is_new(), "{:?}", machine.world);
            assert_eq!(machine.world.legacy, Earlier::Absent);
            assert!(machine.backup.is_none() && !machine.staged);
            assert!(Run::resume(&machine.journal).unwrap().is_none());
        }
    }
}

#[test]
fn every_step_is_in_the_journal_before_it_runs() {
    for kind in KINDS {
        let mut machine = Machine::new(kind, INSTALLED);
        machine.run(run(kind), None);
        let mut journal = String::new();
        for action in &machine.actions {
            match action {
                Action::Begin(text) | Action::Append(text) => journal.push_str(text),
                Action::Do(step) => {
                    let line = format!("\nstep {};", step.name());
                    assert!(journal.ends_with(&line), "{step:?} in\n{journal}");
                }
                _ => {}
            }
        }
    }
}

#[test]
fn routes_come_last_when_installing_and_first_when_removing() {
    let steps = |kind| -> Vec<Step> {
        let mut machine = Machine::new(kind, INSTALLED);
        machine.run(run(kind), None);
        let steps = machine.actions.iter().filter_map(|action| match action {
            Action::Do(step) => Some(*step),
            _ => None,
        });
        steps.collect()
    };
    assert_eq!(
        steps(Kind::Install),
        [
            Step::BackUp,
            Step::Stage,
            Step::StopOwner,
            Step::ReplaceProgram,
            Step::WriteConfig,
            Step::Register,
            Step::StartService,
            Step::ConfirmReady,
            Step::RouteHosts,
            Step::RouteDns,
            Step::InstallApp,
            Step::RetireLegacy,
            Step::SetTray,
            Step::SetProfiles
        ]
    );
    assert_eq!(
        steps(Kind::Remove),
        [
            Step::BackUp,
            Step::DetachDns,
            Step::DetachHosts,
            Step::RestoreSystemDns,
            Step::ClearProfiles,
            Step::RemoveTasks,
            Step::StopOwner,
            Step::DeleteService,
            Step::DeleteFiles
        ]
    );
}

/// One fault anywhere, then as many restarts as needed without another one.
#[test]
fn any_single_fault_ends_in_the_old_or_the_new_state() {
    let mut runs = 0;
    for kind in KINDS {
        for start in starts() {
            for at in 0..action_count(kind, start) {
                for fault in FAULTS {
                    let mut machine = Machine::new(kind, start);
                    let mut outcome = machine.run(run(kind), Some((at, fault)));
                    if let Some(outcome) = &outcome {
                        machine.check_outcome(outcome);
                    }
                    outcome = machine.restart().or(outcome);
                    let place = || format!("{kind:?} {start:?} {at} {fault:?}\n{outcome:?}");
                    assert!(machine.is_old() || machine.is_new(), "{}", place());
                    runs += 1;
                }
            }
        }
    }
    println!("{runs} runs");
    assert!(runs > 1000);
}

/// A second fault while the first one is being repaired. The last restart is undisturbed.
#[test]
fn a_fault_during_the_repair_is_repaired_as_well() {
    let mut runs = 0;
    for kind in KINDS {
        for start in starts() {
            for at in 0..action_count(kind, start) {
                for fault in FAULTS {
                    let mut first = Machine::new(kind, start);
                    let outcome = first.run(run(kind), Some((at, fault)));
                    // After a failure the same run already repairs, after a crash the next one.
                    let end = first.actions.len();
                    let crashed = outcome.is_none();
                    for second in 0..40 {
                        for other in FAULTS {
                            let mut machine = Machine::new(kind, start);
                            if crashed {
                                machine.run(run(kind), Some((at, fault)));
                                let Some(next) = Run::resume(&machine.journal).unwrap() else {
                                    continue;
                                };
                                machine.run(next, Some((second, other)));
                            } else if at + 1 + second < end {
                                machine.run_with_two(
                                    run(kind),
                                    (at, fault),
                                    (at + 1 + second, other),
                                );
                            } else {
                                continue;
                            }
                            machine.restart();
                            assert!(
                                machine.is_old() || machine.is_new(),
                                "{kind:?} {start:?} {at} {fault:?}, then {second} {other:?}\n{:?}\n{:#?}",
                                machine.world,
                                machine.actions
                            );
                            runs += 1;
                        }
                    }
                }
            }
        }
    }
    println!("{runs} runs");
    assert!(runs > 10_000);
}

impl Machine {
    fn run_with_two(&mut self, mut run: Run, a: (usize, Fault), b: (usize, Fault)) {
        let mut event = Event::Ok;
        for number in 0..200 {
            let action = run.next(event);
            self.actions.push(action.clone());
            if matches!(action, Action::Finish(_)) {
                return;
            }
            let fault = [a, b].into_iter().find(|(at, _)| *at == number);
            let done = match fault {
                Some((_, Fault::Before)) => {
                    self.tear(&action);
                    false
                }
                Some((_, Fault::CrashBefore)) => {
                    self.tear(&action);
                    return;
                }
                _ => self.act(&action),
            };
            self.check_routes();
            event = match fault {
                Some((_, Fault::CrashAfter)) => return,
                Some((_, Fault::After)) => Event::Failed,
                _ if !done => Event::Failed,
                _ if action == Action::Check(Check::Owner) => Event::Observed(self.before()),
                _ => Event::Ok,
            };
        }
        panic!("never finishes");
    }
}

/// Runs until `stop` says so, and returns the outcome if it got that far.
fn drive(machine: &mut Machine, mut run: Run, fails: impl Fn(&Action) -> bool) -> Outcome {
    let mut event = Event::Ok;
    loop {
        let action = run.next(event);
        machine.actions.push(action.clone());
        if let Action::Finish(outcome) = action {
            return outcome;
        }
        let failed = fails(&action) || !machine.act(&action);
        machine.check_routes();
        event = if failed {
            Event::Failed
        } else if action == Action::Check(Check::Owner) {
            Event::Observed(machine.before())
        } else {
            Event::Ok
        };
    }
}

#[test]
fn one_route_is_enough_and_none_is_not() {
    let fails = |steps: &'static [Step]| move |action: &Action| matches!(action, Action::Do(step) if steps.contains(step));
    for (steps, code) in [
        (&[Step::RouteHosts][..], 0),
        (&[Step::RouteDns][..], 0),
        (&[Step::RouteHosts, Step::RouteDns][..], 2),
    ] {
        for start in [FRESH, INSTALLED] {
            let mut machine = Machine::new(Kind::Install, start);
            let outcome = drive(&mut machine, run(Kind::Install), fails(steps));
            assert_eq!(outcome.exit_code(), code, "{steps:?}");
            let expected = if code == 0 {
                machine.is_new()
            } else {
                machine.is_old()
            };
            assert!(expected, "{steps:?} {start:?}");
        }
    }
    // Removing needs both gone. The one that was already removed comes back.
    let mut machine = Machine::new(Kind::Remove, INSTALLED);
    let outcome = drive(&mut machine, run(Kind::Remove), fails(&[Step::DetachHosts]));
    assert_eq!(
        outcome,
        Outcome::RolledBack(Cause::Failed(Step::DetachHosts))
    );
    assert_eq!(outcome.exit_code(), 2);
    assert!(machine.is_old());
}

#[test]
fn a_route_that_stays_keeps_the_new_service_running() {
    let fails = |action: &Action| {
        matches!(
            action,
            Action::Append(line) if line.contains("committed")
        ) || matches!(action, Action::Undo(Step::RouteHosts))
    };
    let mut machine = Machine::new(Kind::Install, FRESH);
    let outcome = drive(&mut machine, run(Kind::Install), fails);
    assert_eq!(outcome, Outcome::Unfinished(Step::RouteHosts));
    assert_eq!(outcome.exit_code(), 2);
    assert_eq!(machine.world.service, Earlier::Running);
    // The other route was still taken out.
    assert_eq!(machine.world.dns, Version::None);

    // The next start finishes the way back.
    let next = Run::resume(&machine.journal).unwrap().unwrap();
    let outcome = machine.run(next, None).unwrap();
    assert_eq!(outcome, Outcome::RolledBack(Cause::Interrupted));
    assert!(machine.is_old());
}

#[test]
fn extras_only_warn_but_leftovers_of_a_removal_do_not_count_as_removed() {
    let fails = |failing: &'static [Step]| move |action: &Action| matches!(action, Action::Do(step) if failing.contains(step));
    let extras = &[
        Step::InstallApp,
        Step::RetireLegacy,
        Step::SetTray,
        Step::SetProfiles,
    ];
    let mut machine = Machine::new(Kind::Install, FRESH);
    let outcome = drive(&mut machine, run(Kind::Install), fails(extras));
    let warnings = extras.to_vec();
    assert_eq!(outcome, Outcome::Done { warnings });

    let mut machine = Machine::new(Kind::Remove, INSTALLED);
    let outcome = drive(&mut machine, run(Kind::Remove), fails(&[Step::StopOwner]));
    assert_eq!(outcome, Outcome::Unfinished(Step::StopOwner));
    assert_eq!(outcome.exit_code(), 1);
    // No traffic leads into it any more, and trying again finishes the job.
    assert_eq!([machine.world.hosts, machine.world.dns], [Version::None; 2]);
    let next = Run::resume(&machine.journal).unwrap().unwrap();
    assert_eq!(next.kind(), Kind::Remove);
    let outcome = machine.run(next, None).unwrap();
    assert_eq!(outcome, Outcome::Done { warnings: vec![] });
    assert!(machine.is_new());
}

#[test]
fn a_service_that_cannot_be_stopped_leaves_everything_as_it_was() {
    let mut machine = Machine::new(Kind::Install, INSTALLED);
    machine.refuses_stop = usize::MAX;
    let outcome = machine.run(run(Kind::Install), None).unwrap();
    assert_eq!(outcome, Outcome::RolledBack(Cause::Failed(Step::StopOwner)));
    // The tray runs again, nothing is staged, and nobody has to repair anything.
    assert!(machine.is_old() && !machine.staged && machine.backup.is_none());
    assert_eq!(Run::resume(&machine.journal).unwrap().map(|_| ()), None);
}

#[test]
fn repairing_again_at_once_never_gets_stuck() {
    let steps = action_count(Kind::Install, INSTALLED);
    for crash in 0..steps {
        for start_takes in 0..steps * 2 {
            let mut machine = Machine::new(Kind::Install, INSTALLED);
            machine.start_takes = start_takes;
            machine.run(run(Kind::Install), Some((crash, Fault::CrashAfter)));
            // The user clicks Repair until it works, without a pause.
            let mut tries = 0;
            while !machine.is_new() || Run::resume(&machine.journal).unwrap().is_some() {
                tries += 1;
                assert!(
                    tries < 40,
                    "stuck after {crash}, {start_takes}: {:#?}",
                    machine.world
                );
                if let Some(next) = Run::resume(&machine.journal).unwrap() {
                    let outcome = machine.run(next, None).unwrap();
                    machine.check_outcome(&outcome);
                    if matches!(outcome, Outcome::Unfinished(_)) {
                        continue;
                    }
                }
                // What an earlier try installed is the old version for this one.
                let world = &mut machine.world;
                for part in [
                    &mut world.program,
                    &mut world.config,
                    &mut world.hosts,
                    &mut world.dns,
                    &mut world.profiles,
                    &mut world.app,
                ] {
                    if *part == Version::New {
                        *part = Version::Old;
                    }
                }
                machine.start = machine.world;
                let outcome = machine.run(run(Kind::Install), None).unwrap();
                machine.check_outcome(&outcome);
            }
        }
    }
}

#[test]
fn a_cancel_undoes_everything_until_the_commit_point() {
    for kind in KINDS {
        for start in starts() {
            for at in 0..action_count(kind, start) {
                let mut machine = Machine::new(kind, start);
                let mut run = run(kind);
                let (mut event, mut number, mut accepted) = (Event::Ok, 0, false);
                let outcome = loop {
                    let action = run.next(event);
                    if let Action::Finish(outcome) = action {
                        break outcome;
                    }
                    // While this action is running.
                    if number == at {
                        accepted = run.cancel();
                    }
                    number += 1;
                    assert!(machine.act(&action));
                    machine.check_routes();
                    event = if action == Action::Check(Check::Owner) {
                        Event::Observed(machine.before())
                    } else {
                        Event::Ok
                    };
                };
                if accepted {
                    let cancelled = [
                        Outcome::RolledBack(Cause::Cancelled),
                        Outcome::Refused(Refusal::Cancelled),
                    ];
                    assert!(cancelled.contains(&outcome), "{at} {outcome:?}");
                    assert!(machine.is_old());
                } else {
                    assert_eq!(outcome, Outcome::Done { warnings: vec![] }, "{at}");
                    assert!(machine.is_new());
                }
            }
        }
    }
}

#[test]
fn refused_checks_change_nothing() {
    for (refusal, code) in [
        (Refusal::Preflight(3), 3),
        (Refusal::Preflight(4), 4),
        (Refusal::Cancelled, 1),
    ] {
        let mut run = run(Kind::Install);
        assert_eq!(run.next(Event::Ok), Action::Check(Check::Preflight));
        let end = run.next(Event::Refused(refusal));
        assert_eq!(end, Action::Finish(Outcome::Refused(refusal)));
        assert_eq!(Outcome::Refused(refusal).exit_code(), code);
    }
    let mut run = run(Kind::Remove);
    assert_eq!(run.next(Event::Ok), Action::Check(Check::Owner));
    let end = run.next(Event::Refused(Refusal::ForeignService));
    assert_eq!(
        end,
        Action::Finish(Outcome::Refused(Refusal::ForeignService))
    );
}

#[test]
fn a_journal_is_read_back_exactly_or_not_at_all() {
    let text = "vasleshkon-journal 1;\n\
                begin op-1 install service=running legacy=absent tray=stopped program=present \
                config=absent;\nstep back-up;\nstep stage;";
    let run = Run::resume(text).unwrap().unwrap();
    assert_eq!((run.id(), run.kind()), ("op-1", Kind::Install));
    let before = Before {
        service: Earlier::Running,
        legacy: Earlier::Absent,
        tray: Earlier::Stopped,
        program: true,
        config: false,
    };
    assert_eq!(run.before(), Some(before));

    // Cut short anywhere, it is still readable, also when the next line follows the torn one.
    for end in 0..text.len() {
        for next in ["", "\nstep stage;", "\nclosed;"] {
            let begun = end > text.find("config=absent").unwrap() + 13;
            let result = Run::resume(&format!("{}{next}", &text[..end]));
            match (begun, next) {
                (true, "\nclosed;") => assert!(result.unwrap().is_none()),
                (true, _) => assert!(result.unwrap().is_some()),
                // Only a caller that ignores a failed start could write this.
                (false, _) if !next.is_empty() => {}
                (false, _) => assert!(result.unwrap().is_none()),
            }
        }
    }
    for damaged in [
        text.replace("journal 1", "journal 2"),
        text.replace("install", "upgrade"),
        text.replace("op-1", "../op"),
        text.replace("legacy=absent ", ""),
        text.replace("step stage", "step unknown"),
        // A step of the other operation, and one from after the commit point.
        text.replace("step stage", "step delete-files"),
        text.replace("step stage", "step set-tray"),
        format!("{text}\ncommitted;\nstep stage;"),
        format!("{text}\ncommitted;\ncommitted;"),
    ] {
        assert_eq!(Run::resume(&damaged).err(), Some(Damaged), "{damaged}");
    }
}

/// The commit line reached the disk although writing it failed, and then the power goes.
#[test]
fn an_uncertain_commit_is_never_resumed_the_wrong_way() {
    for kind in KINDS {
        let commit = |action: &Action| matches!(action, Action::Append(s) if s.contains("commit"));
        let mut machine = Machine::new(kind, INSTALLED);
        machine.run(run(kind), None);
        let at = machine.actions.iter().position(commit).unwrap();
        // The crash hits each of the actions that follow.
        for later in 1..20 {
            for crash in [Fault::CrashBefore, Fault::CrashAfter] {
                let mut machine = Machine::new(kind, INSTALLED);
                let faults = [(at, Fault::After), (at + later, crash)];
                machine.run_with_two(run(kind), faults[0], faults[1]);
                machine.restart();
                assert!(machine.is_old() || machine.is_new(), "{:?}", machine.world);
            }
        }
    }
    // Neither the commit nor the way back can be written. The new state works and stays, but it
    // is not called done. What the disk says decides at the next start.
    let fails = |action: &Action| matches!(action, Action::Append(s) if !s.contains("step"));
    let mut machine = Machine::new(Kind::Install, FRESH);
    let outcome = drive(&mut machine, run(Kind::Install), fails);
    assert_eq!(outcome, Outcome::Unfinished(Step::RouteDns));
    assert!(machine.is_new());
    machine.restart();
    assert!(machine.is_old());
}

#[test]
fn only_our_own_service_and_a_real_folder_may_be_changed() {
    let exe = r"C:\Program Files\VasleshKon\VasleshKon-service.exe";
    let facts = |service| Facts {
        expected_exe: exe.into(),
        service,
        exe_present: Ok(true),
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
    };
    let service = |path: &str, account: &str| {
        facts(Ok(Some(ProxyService {
            path: path.into(),
            account: account.into(),
            auto_start: true,
            demand_start: false,
            running: true,
            pid: 1,
        })))
    };
    let check = |kind, facts: &Facts| check_owner(kind, facts, Ok(false));
    let ours = service(&format!("\"{exe}\""), r"NT AUTHORITY\LocalService");
    let foreign = service(r"C:\Other\app.exe", r"NT AUTHORITY\LocalService");
    let system = service(exe, "LocalSystem");
    for kind in KINDS {
        assert_eq!(check(kind, &facts(Ok(None))), Ok(()));
        assert_eq!(check(kind, &ours), Ok(()));
        assert_eq!(check(kind, &foreign), Err(Refusal::ForeignService));
        let unread = facts(Err(Unreadable));
        assert_eq!(check(kind, &unread), Err(Refusal::Unreadable));
        assert_eq!(check_owner(kind, &ours, Ok(true)), Err(Refusal::Redirected));
        let unknown = check_owner(kind, &ours, Err(Unreadable));
        assert_eq!(unknown, Err(Refusal::Unreadable));
    }
    // Setup must not take over another account, but removing our own program is fine.
    assert_eq!(check(Kind::Install, &system), Err(Refusal::WrongAccount));
    assert_eq!(check(Kind::Remove, &system), Ok(()));
}
