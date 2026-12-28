//! Changes to the machine (B-006 to B-009). They run on their own thread and end with one event.
//!
//! The window has no administrator rights. For its first change it starts the elevated helper,
//! which Windows asks the person about, and keeps it for later ones. Discord's own settings are
//! changed here, with the rights of the person they belong to.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use vk_core::preflight;
use vk_wire::v1::{self, event::Payload};

use crate::operations::State;

/// Carries out changes, one at a time.
pub trait Changer: Send + Sync {
    /// Returns once the change is confirmed or has failed.
    fn change(&self, command: &v1::Command, job: &Job) -> Result<(), Ended>;
    /// Called after `Job::is_cancelled` turned true. The change decides whether it still can stop.
    fn cancel(&self);
    fn answer(&self, question_id: String, choice: i32);
}

/// Why a change did not get to its confirmed end.
#[derive(Debug, PartialEq)]
pub enum Ended {
    Failed(v1::Failure),
    /// The helper is gone, so nobody knows how far it got. It is never tried again.
    Unknown,
}

impl Ended {
    pub(crate) fn failed(code: v1::ErrorCode, detail: &str) -> Self {
        Self::Failed(v1::Failure {
            code: code.into(),
            detail: detail.into(),
            ..Default::default()
        })
    }
}

/// The running change, as the window sees it.
pub struct Job {
    pub(crate) state: Arc<State>,
    pub(crate) id: String,
    pub(crate) cancelled: Arc<AtomicBool>,
}

impl Job {
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    pub fn send(&self, payload: Payload) {
        self.state.send(&self.id, payload);
    }

    pub fn line(&self, line: &preflight::Line) {
        let (severity, text) = match line {
            preflight::Line::Ok(text) => (v1::Severity::Good, text),
            preflight::Line::Info(text) => (v1::Severity::Info, text),
            preflight::Line::Bad(text) => (v1::Severity::Bad, text),
        };
        self.send(Payload::Line(v1::Line {
            severity: severity.into(),
            time: String::new(),
            text: text.clone(),
        }));
    }
}

#[cfg(windows)]
pub use windows::{Desktop, Elevated};

#[cfg(windows)]
mod windows {
    use std::io;
    use std::os::windows::io::OwnedHandle;
    use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
    use std::time::Duration;

    use vk_core::cli::roblox_line;
    use vk_core::diagnose::bridge_ready;
    use vk_core::ports::Observer;
    use vk_core::preflight::Line;
    use vk_core::services::Service;
    use vk_core::status::evaluate;
    use vk_windows::desktop::{self, Profiles};
    use vk_windows::elevate::{self, Helper, Link};
    use vk_windows::observe::WindowsObserver;
    use vk_windows::reason;
    use vk_wire::v1::{self, command::Action, host_frame::Kind, reply::Result as Answer};

    use super::{Changer, Ended, Job, Payload};

    /// What a change needs from the desktop it runs on.
    pub trait Desktop: Observer + Send + Sync {
        /// Starts the helper with these arguments, after Windows has asked the person.
        fn launch(&self, args: &[&str]) -> io::Result<OwnedHandle>;
        /// Returns a line to print, if any.
        fn discord(&self, what: Profiles) -> io::Result<Option<Line>>;
    }

    impl Desktop for WindowsObserver {
        fn launch(&self, args: &[&str]) -> io::Result<OwnedHandle> {
            let program = elevate::own_folder()?.join("VasleshKon-service.exe");
            elevate::launch(&program, args)
        }

        fn discord(&self, what: Profiles) -> io::Result<Option<Line>> {
            desktop::change_own_profiles(what)
        }
    }

    /// Changes the machine through the helper.
    pub struct Elevated<D> {
        desktop: D,
        /// Kept from the first change on. Only the running change uses it.
        connection: Mutex<Option<Connection>>,
        /// The helper's name for the running change, once it has accepted it.
        accepted: Mutex<Option<(String, Arc<Link>)>>,
    }

    const LAST_MOMENTS: Duration = Duration::from_secs(1);

    struct Connection {
        helper: Helper,
        /// `None` once it broke while the helper may still be running.
        link: Option<Arc<Link>>,
    }

    fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
        mutex.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn command(id: &str, action: Action) -> v1::Command {
        v1::Command {
            id: id.into(),
            expected_revision: 0,
            action: Some(action),
        }
    }

    impl<D: Desktop> Elevated<D> {
        pub fn new(desktop: D) -> Self {
            Self {
                desktop,
                connection: Mutex::default(),
                accepted: Mutex::default(),
            }
        }

        /// Starts the helper unless it still runs, so the person is asked at most once for each.
        fn connect(&self, job: &Job) -> Result<Arc<Link>, Ended> {
            let failed = |error: io::Error| {
                let why = reason(&error);
                job.line(&Line::Bad(format!("The setup could not be started: {why}")));
                Ended::failed(v1::ErrorCode::ServiceUnavailable, "no setup helper")
            };
            let mut slot = lock(&self.connection);
            // A lost connection to a helper that still runs is made again without a prompt.
            if let Some(connection) = &mut *slot
                && connection.link.is_none()
                && connection.helper.is_running_after(LAST_MOMENTS)
            {
                let link = connection.helper.connect().map_err(failed)?;
                connection.link = Some(Arc::new(link));
            }
            if !slot.as_ref().is_some_and(|c| c.helper.is_running()) {
                let helper = Helper::start(|args| self.desktop.launch(args));
                let helper = helper.map_err(|error| match elevate::is_refused(&error) {
                    true => Ended::failed(v1::ErrorCode::Cancelled, "the prompt was declined"),
                    false => failed(error),
                })?;
                *slot = Some(Connection { helper, link: None });
            }
            let connection = slot.as_mut().expect("just filled");
            if connection.link.is_none() {
                let link = connection.helper.connect().map_err(failed)?;
                connection.link = Some(Arc::new(link));
            }
            Ok(connection.link.clone().expect("just filled"))
        }

        /// The next frame, or `None` after forgetting a connection that is gone.
        fn next(&self, link: &Link) -> Option<Kind> {
            let frame = link.next();
            if frame.is_none()
                && let Some(connection) = &mut *lock(&self.connection)
            {
                connection.link = None;
            }
            frame
        }

        /// Sends a command and waits for its reply. Nothing else is due before that.
        fn ask(&self, link: &Link, command: v1::Command) -> Option<Answer> {
            let id = command.id.clone();
            // A link that broke since the last change shows here or in `next`.
            link.send(command);
            loop {
                match self.next(link)? {
                    Kind::Reply(reply) if reply.command_id == id => return reply.result,
                    _ => {}
                }
            }
        }

        /// Has the helper carry out the change, and passes on what it says meanwhile.
        fn elevated(&self, change: &v1::Command, job: &Job) -> Result<(), Ended> {
            let gone = || {
                let detail = "the setup helper ended before the change began";
                Ended::failed(v1::ErrorCode::ServiceUnavailable, detail)
            };
            let link = self.connect(job)?;
            // The helper counts its own changes. This window has already checked its own number.
            let refresh = command("state", Action::RefreshStatus(v1::RefreshStatus {}));
            let Some(Answer::Snapshot(snapshot)) = self.ask(&link, refresh) else {
                return Err(gone());
            };
            if job.is_cancelled() {
                return Err(Ended::failed(v1::ErrorCode::Cancelled, "cancelled"));
            }
            let change = v1::Command {
                expected_revision: snapshot.revision,
                ..change.clone()
            };
            // From here on it may have begun, so silence means that nobody knows.
            match self.ask(&link, change).ok_or(Ended::Unknown)? {
                Answer::Accepted(accepted) => {
                    *lock(&self.accepted) = Some((accepted.operation_id, link.clone()));
                    // It came too early to be passed on. Twice does no harm.
                    if job.is_cancelled() {
                        self.cancel();
                    }
                }
                Answer::Failure(failure) => return Err(Ended::Failed(failure)),
                _ => return Err(Ended::Unknown),
            }
            loop {
                let Kind::Event(event) = self.next(&link).ok_or(Ended::Unknown)? else {
                    continue;
                };
                match event.payload {
                    // This window reads the state itself before it calls the change confirmed.
                    Some(Payload::Confirmed(_)) => return Ok(()),
                    Some(Payload::Failed(failure)) => return Err(Ended::Failed(failure)),
                    Some(payload) => job.send(payload),
                    None => {}
                }
            }
        }

        /// The original's rules for Discord and the other apps after a change that worked.
        /// Nothing here can turn that change into a failure.
        fn follow_up(&self, action: &Action, job: &Job) {
            let restarts = match action {
                Action::Apply(apply) => apply.restart_apps,
                Action::Start(_) => true,
                Action::Stop(_) | Action::Remove(_) => {
                    self.discord(Profiles::Clear, job);
                    return;
                }
                _ => return,
            };
            let facts = self.desktop.observe();
            let services = evaluate(&facts).services;
            let has_discord = services.contains(&Service::Discord);
            // Not what the settings say: Discord cannot update through a bridge that failed.
            let profiles = match (has_discord, bridge_ready(&facts)) {
                (true, true) => Profiles::BridgeOn,
                (true, false) => Profiles::BridgeOff,
                (false, _) => Profiles::Clear,
            };
            // Starting without Discord leaves it alone, as only a new selection takes it out.
            if has_discord || matches!(action, Action::Apply(_)) {
                self.discord(profiles, job);
            }
            if !restarts {
                return;
            }
            if has_discord {
                self.discord(Profiles::Restart, job);
            }
            if services.contains(&Service::Roblox) {
                let processes = facts.processes.unwrap_or_default();
                let names: Vec<_> = processes.iter().map(|p| p.name.as_str()).collect();
                job.line(&roblox_line(&names));
            }
        }

        /// `None` if it did not work, and otherwise whether there was something to say.
        fn discord(&self, what: Profiles, job: &Job) -> Option<bool> {
            match self.desktop.discord(what) {
                Ok(line) => {
                    line.iter().for_each(|line| job.line(line));
                    Some(line.is_some())
                }
                Err(error) => {
                    let why = reason(&error);
                    job.line(&Line::Info(match what {
                        Profiles::Restart => why,
                        _ => format!("Discord was not updated: {why}"),
                    }));
                    None
                }
            }
        }

        fn fix_discord(&self, job: &Job) -> Result<(), Ended> {
            let refuse = |text: &str| {
                job.line(&Line::Bad(text.into()));
                Err(Ended::failed(v1::ErrorCode::ServiceUnavailable, text))
            };
            let facts = self.desktop.observe();
            if !evaluate(&facts).actions.can_fix_discord {
                return refuse("Install and start VasleshKon with Discord selected.");
            }
            if !bridge_ready(&facts) {
                return refuse("The update bridge is off. Enable it in Settings and click Apply.");
            }
            match self.discord(Profiles::Repair, job) {
                None => Err(Ended::failed(
                    v1::ErrorCode::Internal,
                    "Discord's settings could not be changed",
                )),
                // It only has something to say when there is no Discord to repair.
                Some(true) => {
                    let text = "If setup fails, run this repair again.";
                    job.line(&Line::Info(text.into()));
                    Ok(())
                }
                Some(false) => {
                    let text = "Connected Discord to the local update bridge.";
                    job.line(&Line::Ok(text.into()));
                    self.discord(Profiles::Restart, job);
                    Ok(())
                }
            }
        }
    }

    impl<D: Desktop> Changer for Elevated<D> {
        fn change(&self, command: &v1::Command, job: &Job) -> Result<(), Ended> {
            let Some(action) = &command.action else {
                return Err(Ended::failed(v1::ErrorCode::MalformedRequest, "no action"));
            };
            if matches!(action, Action::FixDiscord(_)) {
                return self.fix_discord(job);
            }
            let result = self.elevated(command, job);
            *lock(&self.accepted) = None;
            result?;
            self.follow_up(action, job);
            Ok(())
        }

        fn cancel(&self) {
            if let Some((operation_id, link)) = &*lock(&self.accepted) {
                let operation_id = operation_id.clone();
                link.send(command(
                    "cancel",
                    Action::Cancel(v1::Cancel { operation_id }),
                ));
            }
        }

        fn answer(&self, question_id: String, choice: i32) {
            if let Some((operation_id, link)) = &*lock(&self.accepted) {
                let answer = v1::Answer {
                    operation_id: operation_id.clone(),
                    question_id,
                    choice,
                };
                link.send(command("answer", Action::Answer(answer)));
            }
        }
    }
}
