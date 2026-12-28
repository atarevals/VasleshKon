use std::net::Ipv4Addr;
use std::time::Duration;

use vk_core::config::{Dns, Mode};
use vk_core::methods::{Method, MethodState, strategies};
use vk_core::resolver::{Answer, DnsState, Plan};
use vk_core::services::Service;
use vk_core::session::*;

const HOST: &str = "discord.com";
const UPDATE_HOST: &str = "updates.discord.com";
const ZERO: Duration = Duration::ZERO;

fn ms(value: u64) -> Duration {
    Duration::from_millis(value)
}

fn ips(count: u8) -> Vec<Ipv4Addr> {
    (1..=count).map(|n| Ipv4Addr::new(162, 159, 0, n)).collect()
}

fn memory() -> Memory {
    Memory {
        methods: MethodState::default(),
        dns: DnsState::new(Dns::Auto),
    }
}

/// One connection with its memory and a clock.
struct Run {
    session: Session,
    memory: Memory,
    now: Duration,
}

impl Run {
    fn new(host: &str, mode: Mode, addresses: Vec<Ipv4Addr>, mut memory: Memory) -> Self {
        let session = Session::new(host, mode, addresses, &mut memory, ZERO, ZERO);
        Self {
            session,
            memory,
            now: ZERO,
        }
    }

    fn next(&mut self, event: Event) -> Action {
        self.session.next(event, &mut self.memory, self.now)
    }

    fn attempt(&mut self, event: Event) -> Attempt {
        match self.next(event) {
            Action::Try(attempt) => attempt,
            other => panic!("expected an attempt, got {other:?}"),
        }
    }

    /// Answers every attempt with `event` until something else is asked for.
    fn repeat(&mut self, first: Event, event: fn() -> Event) -> (Vec<Attempt>, Action) {
        let mut attempts = Vec::new();
        let mut action = self.next(first);
        while let Action::Try(attempt) = action {
            attempts.push(attempt);
            assert!(attempts.len() < 1000, "the loop never ends");
            action = self.next(event());
        }
        (attempts, action)
    }
}

fn methods(attempts: &[Attempt]) -> Vec<Method> {
    attempts.iter().map(|a| a.method).collect()
}

fn all_methods() -> Vec<Method> {
    strategies().iter().map(|&m| Method::Manual(m)).collect()
}

#[test]
fn first_attempt_uses_the_original_limits() {
    let attempt = |host, mode| Run::new(host, mode, ips(1), memory()).attempt(Event::Start);
    let expected = |method, connect, proof, reply| Attempt {
        address: ips(1)[0],
        method,
        connect_timeout: ms(connect),
        proof,
        reply_timeout: ms(reply),
    };
    let global = Method::Manual(Mode::SplitSni);
    let frag = Method::Manual(Mode::Frag);
    assert_eq!(
        attempt(HOST, Mode::Auto),
        expected(global, 3000, Proof::FirstBytes, 3000)
    );
    assert_eq!(
        attempt(UPDATE_HOST, Mode::Auto),
        expected(global, 1500, Proof::Flight, 2200)
    );
    assert_eq!(
        attempt(UPDATE_HOST, Mode::Frag),
        expected(frag, 3000, Proof::Flight, 6000)
    );
}

#[test]
fn blocked_methods_lead_to_one_tune_and_then_every_method_once() {
    let mut run = Run::new(HOST, Mode::Auto, ips(2), memory());
    assert_eq!(run.attempt(Event::Start).address, ips(2)[0]);
    assert_eq!(run.next(Event::Blocked), Action::Tune);

    // The tune found something new, so that goes first, on the next address.
    run.memory.methods.method = Mode::Oob;
    let attempt = run.attempt(Event::Tuned);
    assert_eq!(attempt.method, Method::Manual(Mode::Oob));
    assert_eq!(attempt.address, ips(2)[1]);

    let (attempts, end) = run.repeat(Event::Blocked, || Event::Blocked);
    let mut tried = methods(&attempts);
    tried.extend([Mode::SplitSni, Mode::Oob].map(Method::Manual));
    let position = |m: &Method| all_methods().iter().position(|other| other == m);
    tried.sort_by_key(position);
    assert_eq!(tried, all_methods());
    assert_eq!(end, Action::Close(Reason::Failed { attempts: 19 }));
}

#[test]
fn a_manual_method_is_tried_once() {
    let mut run = Run::new(HOST, Mode::Frag, ips(3), memory());
    run.attempt(Event::Start);
    let end = Action::Close(Reason::Failed { attempts: 1 });
    assert_eq!(run.next(Event::Blocked), end);
}

#[test]
fn search_stops_after_twenty_seconds_but_the_known_order_does_not() {
    let mut run = Run::new(HOST, Mode::Auto, ips(1), memory());
    run.attempt(Event::Start);
    assert_eq!(run.next(Event::Blocked), Action::Tune);
    run.now = ms(20_000);
    run.attempt(Event::Tuned);
    run.now = ms(20_001);
    let end = Action::Close(Reason::Failed { attempts: 2 });
    assert_eq!(run.next(Event::Blocked), end);

    // A method the tune just found is tried even when the search is out of time.
    let mut run = Run::new(HOST, Mode::Auto, ips(1), memory());
    run.attempt(Event::Start);
    run.next(Event::Blocked);
    run.now = ms(30_000);
    run.memory.methods.method = Mode::Multi;
    assert_eq!(
        run.attempt(Event::Tuned).method,
        Method::Manual(Mode::Multi)
    );
}

#[test]
fn no_connect_keeps_the_method_and_refreshes_the_addresses_once() {
    for (count, tries) in [(1, 1), (2, 2), (3, 3), (6, 3)] {
        let mut run = Run::new(HOST, Mode::Auto, ips(count), memory());
        let (attempts, action) = run.repeat(Event::Start, || Event::NoConnect);
        assert_eq!(action, Action::Refresh);
        let addresses: Vec<_> = attempts.iter().map(|a| a.address).collect();
        assert_eq!(addresses, ips(count)[..tries]);
        assert!(attempts.iter().all(|a| a.method == attempts[0].method));

        let fresh = vec![Ipv4Addr::new(8, 8, 8, 8)];
        let attempt = run.attempt(Event::Refreshed(Some(fresh.clone())));
        assert_eq!(attempt.address, fresh[0]);
        assert_eq!(
            run.next(Event::NoConnect),
            Action::Close(Reason::Unreachable)
        );
    }
}

#[test]
fn a_useless_refresh_ends_the_connection() {
    for fresh in [None, Some(vec![]), Some(ips(1))] {
        for host in [HOST, UPDATE_HOST] {
            let mut run = Run::new(host, Mode::Auto, ips(1), memory());
            run.attempt(Event::Start);
            assert_eq!(run.next(Event::NoConnect), Action::Refresh);
            let end = run.next(Event::Refreshed(fresh.clone()));
            assert_eq!(end, Action::Close(Reason::Unreachable), "{host}");
        }
    }
}

#[test]
fn a_blocked_attempt_resets_the_no_connect_count() {
    let mut run = Run::new(HOST, Mode::Auto, ips(3), memory());
    run.attempt(Event::Start);
    run.attempt(Event::NoConnect);
    run.attempt(Event::NoConnect);
    assert_eq!(run.next(Event::Blocked), Action::Tune);
    run.attempt(Event::Tuned);
    run.attempt(Event::NoConnect);
    run.attempt(Event::NoConnect);
    assert_eq!(run.next(Event::NoConnect), Action::Refresh);
}

#[test]
fn update_hosts_vary_the_address_and_stop_after_64_attempts() {
    let mut run = Run::new(UPDATE_HOST, Mode::Auto, ips(5), memory());
    let (attempts, end) = run.repeat(Event::Start, || Event::Blocked);
    assert_eq!(attempts.len(), 64);
    assert_eq!(end, Action::Close(Reason::Failed { attempts: 64 }));
    let start: Vec<_> = attempts[..5].iter().map(|a| a.address).collect();
    assert_eq!(start, ips(5));
    assert_eq!(
        methods(&attempts[..4]),
        [
            Method::Manual(Mode::SplitSni),
            Method::Manual(Mode::Split2),
            Method::Plain,
            Method::Packed
        ]
    );

    // Two addresses give fewer pairs than the limit: 21 methods on each.
    let mut run = Run::new(UPDATE_HOST, Mode::Auto, ips(2), memory());
    let (attempts, _) = run.repeat(Event::Start, || Event::Blocked);
    assert_eq!(attempts.len(), 42);
}

#[test]
fn update_hosts_stop_after_eleven_seconds() {
    let mut run = Run::new(UPDATE_HOST, Mode::Auto, ips(5), memory());
    run.attempt(Event::Start);
    run.now = ms(10_999);
    run.attempt(Event::Blocked);
    run.now = ms(11_000);
    let end = Action::Close(Reason::Failed { attempts: 2 });
    assert_eq!(run.next(Event::Blocked), end);
}

#[test]
fn update_hosts_refresh_after_five_dead_addresses() {
    let mut run = Run::new(UPDATE_HOST, Mode::Auto, ips(8), memory());
    let (attempts, action) = run.repeat(Event::Start, || Event::NoConnect);
    assert_eq!((attempts.len(), action), (5, Action::Refresh));
    // The plan starts over with the same first method.
    let fresh = vec![Ipv4Addr::new(8, 8, 8, 8)];
    let attempt = run.attempt(Event::Refreshed(Some(fresh.clone())));
    assert_eq!(
        (attempt.address, attempt.method),
        (fresh[0], attempts[0].method)
    );
}

#[test]
fn previews_try_a_second_method_without_global_tuning_and_remember_the_address() {
    for host in [
        "media.discordapp.net",
        "cdn.discordapp.com",
        "images-ext-1.discordapp.net",
    ] {
        let mut run = Run::new(host, Mode::Auto, ips(3), memory());
        let first = run.attempt(Event::Start);
        assert_eq!(first.proof, Proof::Flight);
        let second = run.attempt(Event::Blocked);
        assert_ne!(second.method, first.method);
        assert_ne!(second.address, first.address);
        assert_eq!(run.next(Event::Connected), Action::Relay { save: None });
        let mut retry = Run::new(host, Mode::Auto, ips(3), run.memory);
        let reused = retry.attempt(Event::Start);
        assert_eq!(reused.address, second.address);
        assert_eq!(reused.method, second.method);
        assert!(matches!(retry.next(Event::Blocked), Action::Try(_)));
        assert_eq!(retry.memory.methods.method, Mode::SplitSni);
    }
}

#[test]
fn manual_media_selection_is_preserved() {
    let mut run = Run::new("media.discordapp.net", Mode::TlsRec, ips(1), memory());
    assert_eq!(
        run.attempt(Event::Start).method,
        Method::Manual(Mode::TlsRec)
    );
    assert!(matches!(run.next(Event::Blocked), Action::Close(_)));
}

#[test]
fn voice_gateway_reconnects_do_not_wait_for_global_tuning() {
    let host = "c-fra1.discord.media";
    let mut run = Run::new(host, Mode::Auto, ips(2), memory());
    let first = run.attempt(Event::Start);
    assert!(first.connect_timeout + first.reply_timeout < ms(4000));
    assert_eq!(first.proof, Proof::Flight);
    let second = run.attempt(Event::Blocked);
    assert_ne!(first.address, second.address);
    assert_eq!(run.next(Event::Connected), Action::Relay { save: None });
    let mut retry = Run::new(host, Mode::Auto, ips(2), run.memory);
    assert_eq!(retry.attempt(Event::Start).address, second.address);
}

#[test]
fn a_failed_voice_reconnect_does_not_leave_unreachable_ips_cached() {
    let host = "voice.discord.media";
    let mut memory = memory();
    memory.dns.finish(
        host,
        Some((
            0,
            Answer {
                ips: ips(1),
                ttl: 300,
            },
        )),
        0,
        ZERO,
    );
    let mut run = Run::new(host, Mode::Auto, ips(1), memory);
    run.attempt(Event::Start);
    assert_eq!(run.next(Event::NoConnect), Action::Refresh);
    assert_eq!(
        run.next(Event::Refreshed(None)),
        Action::Close(Reason::Unreachable)
    );
    assert_eq!(run.memory.dns.plan(host, ZERO), Plan::Query);
}

#[test]
fn uploads_prefer_normal_tls_without_retuning_voice_or_gateway() {
    let host = "discord-attachments-uploads-prd.storage.googleapis.com";
    let mut run = Run::new(host, Mode::Auto, ips(1), memory());
    let global = run.memory.methods.method;
    assert_eq!(run.attempt(Event::Start).method, Method::Plain);
    assert_eq!(run.attempt(Event::Blocked).method, Method::Manual(global));
    assert_ne!(run.next(Event::Blocked), Action::Tune);
    assert_eq!(run.next(Event::Connected), Action::Relay { save: None });
    assert_eq!(run.memory.methods.method, global);
}

#[test]
fn a_failed_update_host_forgets_its_addresses_and_methods() {
    let mut memory = memory();
    let answer = Answer {
        ips: ips(1),
        ttl: 300,
    };
    memory.dns.finish(UPDATE_HOST, Some((0, answer)), 0, ZERO);
    let mut run = Run::new(UPDATE_HOST, Mode::Auto, ips(1), memory);
    run.repeat(Event::Start, || Event::Blocked);
    assert_eq!(run.memory.dns.plan(UPDATE_HOST, ZERO), Plan::Query);
    let split = Method::Manual(Mode::SplitSni);
    let methods = &mut run.memory.methods;
    assert!(methods.is_dead(UPDATE_HOST, split, ms(59_999)));
    assert!(!methods.is_dead(UPDATE_HOST, split, ms(60_000)));

    // With one method chosen by hand, the original records nothing.
    let mut run = Run::new(UPDATE_HOST, Mode::SplitSni, ips(1), self::memory());
    run.repeat(Event::Start, || Event::Blocked);
    assert!(!run.memory.methods.is_dead(UPDATE_HOST, split, ZERO));
}

#[test]
fn a_client_that_left_teaches_nothing() {
    let mut run = Run::new(UPDATE_HOST, Mode::Auto, ips(1), memory());
    run.attempt(Event::Start);
    run.attempt(Event::Blocked);
    let end = run.next(Event::ClientGone);
    assert_eq!(end, Action::Close(Reason::ClientGone));
    let split = Method::Manual(Mode::SplitSni);
    assert!(!run.memory.methods.is_dead(UPDATE_HOST, split, ZERO));
}

#[test]
fn a_method_that_keeps_replacing_the_global_one_is_saved() {
    let mut memory = memory();
    // A new host each time, so the method learned for the first one does not go first.
    for (host, save) in [
        ("a.discord.com", None),
        ("b.discord.com", Some(Mode::Split2)),
    ] {
        let mut run = Run::new(host, Mode::Auto, ips(1), memory);
        run.attempt(Event::Start);
        assert_eq!(run.next(Event::Blocked), Action::Tune);
        run.attempt(Event::Tuned);
        assert_eq!(run.next(Event::Connected), Action::Relay { save });
        memory = run.memory;
    }
    assert_eq!(memory.methods.method, Mode::Split2);
}

#[test]
fn manual_mode_learns_nothing() {
    let mut run = Run::new(HOST, Mode::Frag, ips(1), memory());
    run.attempt(Event::Start);
    assert_eq!(run.next(Event::Connected), Action::Relay { save: None });
    assert!(!run.session.closed(0, &mut run.memory, ZERO));
    let order = run.memory.methods.build_order(HOST, Mode::Auto, ZERO);
    assert_eq!(order, [Method::Manual(Mode::SplitSni)]);
}

#[test]
fn only_an_early_silent_close_is_blamed() {
    let split = Method::Manual(Mode::SplitSni);
    for (host, received, elapsed, blamed) in [
        (HOST, 0, 1999, true),
        (HOST, 0, 2000, false),
        (HOST, 1, 0, false),
        (UPDATE_HOST, 0, 60_000, true),
        (UPDATE_HOST, 1, 0, false),
    ] {
        let mut run = Run::new(host, Mode::Auto, ips(2), memory());
        run.attempt(Event::Start);
        run.next(Event::Connected);
        let now = ms(elapsed);
        let result = run.session.closed(received, &mut run.memory, now);
        assert_eq!(result, blamed, "{host} {received} {elapsed}");
        assert_eq!(run.memory.methods.is_dead(host, split, now), blamed);
    }
}

/// Runs a tune against scripted probes. `single` answers probes in order.
fn tune(
    force: bool,
    current: Mode,
    addresses: u8,
    single: &[Probe],
    all: &[&[(Mode, u32)]],
) -> (TuneResult, Vec<TuneAction>, Mode) {
    let mut methods = MethodState::default();
    methods.method = current;
    let mut tune = Tune::new(force, ips(addresses), &methods);
    let (mut single, mut all) = (single.iter(), all.iter());
    let mut log = Vec::new();
    let mut event = TuneEvent::Start;
    loop {
        let action = tune.next(event, &mut methods);
        event = match &action {
            TuneAction::Probe { .. } => TuneEvent::Probed(*single.next().expect("one more probe")),
            TuneAction::ProbeAll { .. } => {
                TuneEvent::ProbedAll(all.next().expect("one more comparison").to_vec())
            }
            &TuneAction::Done(result) => {
                assert!(single.next().is_none() && all.next().is_none(), "{log:?}");
                return (result, log, methods.method);
            }
        };
        log.push(action);
    }
}

#[test]
fn tune_keeps_a_fast_method_after_one_probe() {
    let (result, log, _) = tune(false, Mode::Oob, 1, &[Probe::Passed(900)], &[]);
    assert_eq!(
        result,
        TuneResult::Save {
            method: Mode::Oob,
            ms: 900
        }
    );
    let address = ips(1)[0];
    let method = Mode::Oob;
    assert_eq!(log, [TuneAction::Probe { address, method }]);
}

#[test]
fn tune_gives_up_offline_after_a_second_address() {
    let probes = [Probe::NoConnect, Probe::NoConnect];
    let (result, log, _) = tune(false, Mode::Oob, 2, &probes, &[]);
    assert_eq!(result, TuneResult::Offline);
    let addresses = log.iter().map(|action| match action {
        TuneAction::Probe { address, .. } => *address,
        other => panic!("{other:?}"),
    });
    assert_eq!(addresses.collect::<Vec<_>>(), ips(2));
}

#[test]
fn tune_confirms_the_best_method_and_falls_back_to_the_next() {
    let passed: &[_] = &[(Mode::Oob, 100), (Mode::Split2, 110), (Mode::TlsRec, 200)];
    // Oob scores 125 with its penalty, so Split2 leads. It fails its second probe.
    let probes = [Probe::Blocked, Probe::Blocked, Probe::Passed(100)];
    let (result, log, method) = tune(false, Mode::SplitSni, 1, &probes, &[passed]);
    assert_eq!(
        result,
        TuneResult::Save {
            method: Mode::Oob,
            ms: 100
        }
    );
    assert_eq!(method, Mode::Oob);
    let address = ips(1)[0];
    let probe = |method| TuneAction::Probe { address, method };
    let expected = [
        probe(Mode::SplitSni),
        TuneAction::ProbeAll { address },
        probe(Mode::Split2),
        probe(Mode::Oob),
    ];
    assert_eq!(log, expected);
}

#[test]
fn tune_compares_on_a_second_address_only_when_nothing_worked() {
    let (result, log, method) = tune(true, Mode::Oob, 3, &[], &[&[], &[]]);
    assert_eq!((result, method), (TuneResult::NoneWorked, Mode::Oob));
    let expected = [0, 1].map(|n| TuneAction::ProbeAll { address: ips(3)[n] });
    assert_eq!(log, expected);

    let (result, ..) = tune(true, Mode::Oob, 1, &[], &[&[]]);
    assert_eq!(result, TuneResult::NoneWorked);
}

#[test]
fn tune_replaces_a_slow_method_only_when_clearly_better() {
    // Frag at 100 ms scores 130, so the winner has to score below 90.
    for (candidate, expected) in [
        (
            89,
            TuneResult::Save {
                method: Mode::Split2,
                ms: 89,
            },
        ),
        (90, TuneResult::Keep { ms: 100 }),
    ] {
        let probes = [Probe::Passed(100), Probe::Passed(1)];
        let passed: &[_] = &[(Mode::Split2, candidate)];
        let (result, ..) = tune(false, Mode::Frag, 2, &probes, &[passed]);
        assert_eq!(result, expected, "{candidate}");
    }
    // Nothing else works, but the current method did.
    let (result, _, method) = tune(false, Mode::Frag, 2, &[Probe::Passed(100)], &[&[]]);
    assert_eq!((result, method), (TuneResult::Keep { ms: 100 }, Mode::Frag));
}

#[test]
fn waiting_and_repeated_tunes_are_skipped() {
    // Another caller finished while this one waited.
    assert!(tuned_recently(Some(ms(500)), false, ms(400), ms(600)));
    assert!(!tuned_recently(Some(ms(400)), false, ms(400), ms(600)));
    assert!(tuned_recently(Some(ms(0)), true, ms(19_999), ms(19_999)));
    assert!(!tuned_recently(Some(ms(0)), true, ms(20_000), ms(20_000)));
    assert!(!tuned_recently(None, true, ZERO, ZERO));
}

#[test]
fn the_test_host_follows_the_selection() {
    assert_eq!(test_host(&Service::ALL), "discord.com");
    let services = [Service::Wattpad, Service::Roblox];
    assert_eq!(test_host(&services), "www.roblox.com");
    assert_eq!(test_host(&[Service::Wattpad]), "www.wattpad.com");
}

#[test]
fn the_bridge_tries_every_method_and_ends_with_plain() {
    let mut memory = memory();
    let methods = &mut memory.methods;
    let plan = bridge_plan(UPDATE_HOST, Mode::Auto, &ips(1), methods, ZERO);
    assert_eq!(plan.len(), 21);
    let first: Vec<_> = plan[..4].iter().map(|(method, _)| *method).collect();
    let [sni, two] = [Mode::SplitSni, Mode::Split2].map(Method::Manual);
    assert_eq!(first, [sni, two, Method::Plain, Method::Packed]);

    // A manual method goes first, but the others still follow.
    let plan = bridge_plan(UPDATE_HOST, Mode::Frag, &ips(1), methods, ZERO);
    assert_eq!(plan[0].0, Method::Manual(Mode::Frag));
    assert_eq!((plan.len(), plan[19].0), (20, Method::Plain));
}

#[test]
fn the_bridge_remembers_the_method_and_address_that_worked() {
    let used = Method::Manual(Mode::Multi);
    let first = |mode, method| {
        let methods = &mut MethodState::default();
        bridge_connected(UPDATE_HOST, mode, method, ips(3)[1], methods);
        bridge_plan(UPDATE_HOST, Mode::Auto, &ips(3), methods, ZERO)[0]
    };
    assert_eq!(first(Mode::Auto, used), (used, ips(3)[1]));
    let default = (Method::Manual(Mode::SplitSni), ips(3)[0]);
    assert_eq!(first(Mode::Auto, Method::Plain), default);
    assert_eq!(first(Mode::Multi, used), default);
}
