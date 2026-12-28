//! Installing, repairing and removing as one journalled run (B-006, B-007, B-020).
//! Pure: the caller carries out each action and reports how it went.
//!
//! Every step is written to the journal before it runs. Each operation has one commit point.
//! Before it, a failure, a cancel or an interruption is undone in reverse. After it, the run only
//! goes forward, and an interrupted one repeats everything after that point.
//!
//! Routes lead into the proxy, so they decide where the commit point is. Installing commits once
//! the new service serves and a route leads to it. Removing commits once no route is left, and
//! only then stops the service.

use crate::status::{Fact, Facts, Unreadable, is_local_service, is_owned};

const HEADER: &str = "vasleshkon-journal 1;";

/// A journal line starts with a line break and ends with a semicolon. A line that was cut short
/// by a crash or a full disk is then recognized, whatever is written after it.
fn record(text: &str) -> String {
    format!("\n{text};")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Also repairs and applies changed settings.
    Install,
    Remove,
}

/// One change. After an interruption nobody knows how far it got, so doing or undoing it again must
/// be safe: look first, and succeed without touching anything that is already as it should be. A
/// finished rollback may be undone once more while the earlier service is running again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Copy the program, its config, the hosts file, the DNS rule and the task definitions to
    /// protected storage. Without this copy nothing can be undone.
    BackUp,
    /// Put the new program and config beside the old ones and check them.
    Stage,
    /// Stop the service, the tray and an older version's proxy, and wait until they are gone.
    /// Undo starts again what ran before. A rollback does this step again before it restores
    /// anything, because a running program cannot be replaced. If nothing was replaced yet, it
    /// does not, so a service that refuses to stop cannot block the way back.
    StopOwner,
    ReplaceProgram,
    WriteConfig,
    /// Create the service, or set its start type and recovery actions.
    Register,
    StartService,
    /// The service's own process holds the proxy port and local DNS answers.
    ConfirmReady,
    /// Only one of the two routes has to work. One that fails must leave nothing of its own.
    RouteHosts,
    RouteDns,
    /// Copy the window and everything it needs beside the service. A file in use is a warning, and
    /// the next repair tries again.
    InstallApp,
    /// Remove the scheduled task of an older version.
    RetireLegacy,
    /// Register or remove the tray task, as the settings say.
    SetTray,
    /// Point Discord's updater at the bridge, or take that back.
    SetProfiles,

    DetachDns,
    DetachHosts,
    /// Take back our Cloudflare setting if there is a backup of the earlier one.
    RestoreSystemDns,
    ClearProfiles,
    RemoveTasks,
    DeleteService,
    /// Known program files only. Logs and foreign files stay.
    DeleteFiles,
}

/// The steps before and after the commit point.
pub type Plan = (&'static [Step], &'static [Step]);

const INSTALL: Plan = (
    &[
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
    ],
    &[
        Step::InstallApp,
        Step::RetireLegacy,
        Step::SetTray,
        Step::SetProfiles,
    ],
);

const REMOVE: Plan = (
    &[Step::BackUp, Step::DetachDns, Step::DetachHosts],
    &[
        Step::RestoreSystemDns,
        Step::ClearProfiles,
        Step::RemoveTasks,
        Step::StopOwner,
        Step::DeleteService,
        Step::DeleteFiles,
    ],
);

impl Kind {
    /// The steps before and after the commit point, in order.
    pub const fn plan(self) -> Plan {
        match self {
            Self::Install => INSTALL,
            Self::Remove => REMOVE,
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Install => "install",
            Self::Remove => "remove",
        }
    }
}

impl Step {
    const ALL: [Self; 21] = [
        Self::BackUp,
        Self::Stage,
        Self::StopOwner,
        Self::ReplaceProgram,
        Self::WriteConfig,
        Self::Register,
        Self::StartService,
        Self::ConfirmReady,
        Self::RouteHosts,
        Self::RouteDns,
        Self::InstallApp,
        Self::RetireLegacy,
        Self::SetTray,
        Self::SetProfiles,
        Self::DetachDns,
        Self::DetachHosts,
        Self::RestoreSystemDns,
        Self::ClearProfiles,
        Self::RemoveTasks,
        Self::DeleteService,
        Self::DeleteFiles,
    ];

    /// Used in the journal, so a name must never change its meaning.
    pub const fn name(self) -> &'static str {
        match self {
            Self::BackUp => "back-up",
            Self::Stage => "stage",
            Self::StopOwner => "stop-owner",
            Self::ReplaceProgram => "replace-program",
            Self::WriteConfig => "write-config",
            Self::Register => "register",
            Self::StartService => "start-service",
            Self::ConfirmReady => "confirm-ready",
            Self::RouteHosts => "route-hosts",
            Self::RouteDns => "route-dns",
            Self::InstallApp => "install-app",
            Self::RetireLegacy => "retire-legacy",
            Self::SetTray => "set-tray",
            Self::SetProfiles => "set-profiles",
            Self::DetachDns => "detach-dns",
            Self::DetachHosts => "detach-hosts",
            Self::RestoreSystemDns => "restore-system-dns",
            Self::ClearProfiles => "clear-profiles",
            Self::RemoveTasks => "remove-tasks",
            Self::DeleteService => "delete-service",
            Self::DeleteFiles => "delete-files",
        }
    }

    fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|step| step.name() == name)
    }

    /// Changes that lead traffic into the proxy or away from it.
    const fn is_route(self) -> bool {
        matches!(
            self,
            Self::RouteHosts | Self::RouteDns | Self::DetachDns | Self::DetachHosts
        )
    }

    const fn has_undo(self) -> bool {
        !matches!(self, Self::BackUp | Self::StartService | Self::ConfirmReady)
    }

    /// Worth a warning, but not worth stopping for once the operation is committed.
    const fn is_optional(self) -> bool {
        matches!(
            self,
            Self::InstallApp
                | Self::RetireLegacy
                | Self::SetTray
                | Self::SetProfiles
                | Self::RestoreSystemDns
                | Self::ClearProfiles
        )
    }
}

/// Something that could serve before the operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Earlier {
    Absent,
    Stopped,
    Running,
}

/// What undoing has to bring back. The contents are in the backup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Before {
    pub service: Earlier,
    pub legacy: Earlier,
    pub tray: Earlier,
    pub program: bool,
    pub config: bool,
}

/// Why nothing was started. Nothing has been changed by the run itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The preflight ended with this exit code.
    Preflight(u8),
    Cancelled,
    /// Another service uses our name.
    ForeignService,
    WrongAccount,
    /// The program folder is a link, so its protection could not be trusted.
    Redirected,
    /// Something needed for these checks could not be read.
    Unreadable,
    /// The journal cannot be written, so an interruption could not be repaired.
    NoJournal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    Failed(Step),
    Cancelled,
    /// Found unfinished when the next run started.
    Interrupted,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Refused(Refusal),
    /// The new state is in place. The steps listed did not work, but nothing depends on them.
    Done {
        warnings: Vec<Step>,
    },
    /// The earlier state is back.
    RolledBack(Cause),
    /// This step could not be finished. The journal and the backup stay, and `Run::resume` tries
    /// again. While a route leads into the proxy, the service is left running.
    Unfinished(Step),
}

impl Outcome {
    /// The exit code of the original's command line.
    pub fn exit_code(&self) -> u8 {
        match self {
            Self::Done { .. } => 0,
            Self::Refused(Refusal::Preflight(code)) => *code,
            Self::RolledBack(Cause::Failed(step)) | Self::Unfinished(step) if step.is_route() => 2,
            _ => 1,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Check {
    /// `vk_core::preflight`. Only for installing.
    Preflight,
    /// `check_owner`. Reply `Event::Observed`.
    Owner,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Check(Check),
    /// Start a new journal with this text, replacing a closed one, and flush it to the disk.
    Begin(String),
    /// Append this text and flush it to the disk. After a failure a part of it may stay.
    Append(String),
    Do(Step),
    Undo(Step),
    /// Delete the backup and staged files. The journal is closed, so nothing needs them.
    Discard,
    Finish(Outcome),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// Asks for the first action, and reports that the last one worked.
    Ok,
    /// The last action failed or its result is unknown.
    Failed,
    Refused(Refusal),
    Observed(Before),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum State {
    Start,
    Checking(Check),
    Beginning,
    /// The position in the plan whose journal line is being written.
    Announcing(usize),
    Doing(usize),
    /// A committed run was interrupted, so it starts again with this step.
    Repeating(usize),
    Committing,
    /// The commit line may or may not have reached the disk, so the next one decides.
    Abandoning,
    /// The routes are back as they were. The owner is being stopped before the rest is undone.
    Quieting(usize),
    /// How many journalled steps are still to be undone, not counting the current one.
    Undoing(usize),
    Closing(Outcome),
    Discarding(Outcome),
}

/// One operation from its checks to its outcome.
#[derive(Debug)]
pub struct Run {
    id: String,
    kind: Kind,
    before: Option<Before>,
    state: State,
    /// Steps in the journal, which may have run.
    announced: Vec<Step>,
    committed: bool,
    routed: bool,
    cancelled: bool,
    cause: Cause,
    /// The rollback has stopped the owner.
    quiet: bool,
    /// The first step that could not be undone.
    stuck: Option<Step>,
    warnings: Vec<Step>,
}

/// The journal does not make sense. Nobody may guess what it meant to say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Damaged;

/// Whether this journal belongs to a removal that got to its end, so nobody needs it any more.
pub fn is_finished_removal(journal: &str) -> bool {
    let has = |wanted: &str| journal.lines().any(|line| line == wanted);
    let begin = journal.lines().filter_map(|line| line.strip_suffix(';'));
    has("committed;")
        && has("closed;")
        && !has("undoing;")
        && begin
            .filter_map(parse_begin)
            .any(|(_, kind, _)| kind == Kind::Remove)
}

impl Run {
    /// `id` names the operation in the journal: letters, digits and hyphens.
    pub fn new(id: &str, kind: Kind) -> Self {
        Self {
            id: id.to_owned(),
            kind,
            before: None,
            state: State::Start,
            announced: Vec::new(),
            committed: false,
            routed: false,
            cancelled: false,
            cause: Cause::Interrupted,
            quiet: false,
            stuck: None,
            warnings: Vec::new(),
        }
    }

    /// Continues an interrupted or unfinished run. `None` if the journal is empty or closed.
    /// Call this before `new`, and finish it first.
    pub fn resume(journal: &str) -> Result<Option<Self>, Damaged> {
        // A line without its end was cut short, so its step never started.
        let mut lines = journal.lines().filter(|line| line.ends_with(';'));
        match lines.next() {
            None => return Ok(None),
            Some(HEADER) => {}
            Some(_) => return Err(Damaged),
        }
        let Some(begin) = lines.next() else {
            return Ok(None);
        };
        let (id, kind, before) = parse_begin(begin.trim_end_matches(';')).ok_or(Damaged)?;
        let mut run = Self::new(id, kind);
        run.before = Some(before);
        let (first, second) = kind.plan();
        let mut undoing = false;
        for line in lines {
            match line.trim_end_matches(';').split_once(' ') {
                None if line == "closed;" => return Ok(None),
                None if line == "committed;" && !run.committed => run.committed = true,
                None if line == "undoing;" && !undoing => undoing = true,
                Some(("step", name)) => {
                    let step = Step::from_name(name).ok_or(Damaged)?;
                    let late = run.committed || undoing;
                    if !late && first.contains(&step) {
                        run.announced.push(step);
                    } else if !late || !second.contains(&step) {
                        return Err(Damaged);
                    }
                }
                _ => return Err(Damaged),
            }
        }
        run.state = if run.committed && !undoing {
            // The journal does not say which of the later steps failed, so they all run again.
            State::Repeating(first.len())
        } else {
            run.committed = false;
            State::Undoing(run.announced.len())
        };
        Ok(Some(run))
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    /// What the backup belongs to. `None` until the checks have passed.
    pub fn before(&self) -> Option<Before> {
        self.before
    }

    /// Asks to stop. Returns whether that is still possible. The run then undoes what it did.
    pub fn cancel(&mut self) -> bool {
        let possible = match self.state {
            State::Start | State::Checking(_) | State::Beginning => true,
            State::Announcing(_) | State::Doing(_) => !self.committed,
            _ => false,
        };
        self.cancelled |= possible;
        possible
    }

    /// Takes the result of the last action and returns the next one. After `resume`, the first
    /// event is `Ok`.
    pub fn next(&mut self, event: Event) -> Action {
        let ok = matches!(event, Event::Ok | Event::Observed(_));
        match self.state.clone() {
            State::Start => self.check(match self.kind {
                Kind::Install => Check::Preflight,
                // Removing needs no port and works on every Windows version.
                Kind::Remove => Check::Owner,
            }),
            State::Checking(check) => match event {
                Event::Refused(refusal) => Action::Finish(Outcome::Refused(refusal)),
                Event::Failed => Action::Finish(Outcome::Refused(Refusal::Unreadable)),
                _ if self.cancelled => Action::Finish(Outcome::Refused(Refusal::Cancelled)),
                Event::Observed(before) if check == Check::Owner => {
                    self.before = Some(before);
                    self.state = State::Beginning;
                    let begin = format_begin(&self.id, self.kind, before);
                    Action::Begin(format!("{HEADER}{}", record(&begin)))
                }
                _ => self.check(Check::Owner),
            },
            State::Beginning if ok => self.advance(0),
            State::Beginning => Action::Finish(Outcome::Refused(Refusal::NoJournal)),
            State::Announcing(at) => {
                let step = self.step(at);
                // After the commit point a missing line only means that more steps run again.
                if ok || self.committed {
                    self.announced.push(step);
                    self.state = State::Doing(at);
                    return Action::Do(step);
                }
                self.roll_back(Cause::Failed(step))
            }
            State::Repeating(at) => {
                self.state = State::Doing(at);
                Action::Do(self.step(at))
            }
            State::Doing(at) => self.done(at, ok),
            State::Committing if ok => {
                self.committed = true;
                self.advance(self.kind.plan().0.len())
            }
            State::Committing => {
                self.state = State::Abandoning;
                Action::Append(record("undoing"))
            }
            State::Abandoning if ok => self.roll_back(Cause::Failed(self.commit_step())),
            // Going back now could be mistaken for a committed run after a crash. The new state
            // works, so leave it. The next start goes by what the disk says.
            State::Abandoning => Action::Finish(Outcome::Unfinished(self.commit_step())),
            State::Quieting(left) if ok => self.undo(left),
            State::Quieting(_) => Action::Finish(Outcome::Unfinished(Step::StopOwner)),
            State::Undoing(left) => {
                if !ok && let Some(&step) = self.announced.get(left) {
                    self.stuck.get_or_insert(step);
                }
                self.undo(left)
            }
            State::Closing(outcome) if ok => {
                self.state = State::Discarding(outcome);
                Action::Discard
            }
            // The next start repeats some steps, so it still needs the backup.
            State::Closing(outcome) | State::Discarding(outcome) => Action::Finish(outcome),
        }
    }

    fn step(&self, at: usize) -> Step {
        let (first, second) = self.kind.plan();
        first
            .get(at)
            .or_else(|| second.get(at - first.len()))
            .copied()
            .unwrap_or(Step::BackUp)
    }

    /// The last step before the commit point, always a route.
    fn commit_step(&self) -> Step {
        self.step(self.kind.plan().0.len() - 1)
    }

    fn check(&mut self, check: Check) -> Action {
        self.state = State::Checking(check);
        Action::Check(check)
    }

    fn advance(&mut self, at: usize) -> Action {
        let (first, second) = self.kind.plan();
        if !self.committed && self.cancelled {
            return self.roll_back(Cause::Cancelled);
        }
        if !self.committed && at == first.len() {
            self.state = State::Committing;
            return Action::Append(record("committed"));
        }
        if at == first.len() + second.len() {
            let warnings = std::mem::take(&mut self.warnings);
            return self.close(Outcome::Done { warnings });
        }
        self.state = State::Announcing(at);
        Action::Append(record(&format!("step {}", self.step(at).name())))
    }

    fn done(&mut self, at: usize, ok: bool) -> Action {
        let step = self.step(at);
        if step.is_route() && self.kind == Kind::Install {
            self.routed |= ok;
            // The DNS rule is the last chance for a route.
            if step == Step::RouteDns && !self.routed {
                return self.roll_back(Cause::Failed(step));
            }
        } else if !ok && !self.committed {
            return self.roll_back(Cause::Failed(step));
        } else if !ok && step.is_optional() {
            self.warnings.push(step);
        } else if !ok {
            return Action::Finish(Outcome::Unfinished(step));
        }
        self.advance(at + 1)
    }

    fn roll_back(&mut self, cause: Cause) -> Action {
        self.cause = cause;
        self.undo(self.announced.len())
    }

    fn undo(&mut self, mut left: usize) -> Action {
        while left > 0 {
            left -= 1;
            let step = self.announced[left];
            // A route that is still there needs the service behind it.
            if let Some(stuck) = self.stuck
                && stuck.is_route()
                && !step.is_route()
            {
                break;
            }
            if !step.is_route() && !self.quiet && self.needs_quiet() {
                self.quiet = true;
                self.state = State::Quieting(left + 1);
                return Action::Do(Step::StopOwner);
            }
            if step.has_undo() {
                self.state = State::Undoing(left);
                return Action::Undo(step);
            }
        }
        match self.stuck {
            Some(step) => Action::Finish(Outcome::Unfinished(step)),
            None => self.close(Outcome::RolledBack(self.cause)),
        }
    }

    /// Only what follows `StopOwner` needs a stopped owner to be undone. If that was the last step,
    /// it may have failed because the service refuses to stop, and would only fail again.
    fn needs_quiet(&self) -> bool {
        let stopped = self.announced.iter().position(|&s| s == Step::StopOwner);
        stopped.is_some_and(|at| at + 1 < self.announced.len())
    }

    fn close(&mut self, outcome: Outcome) -> Action {
        self.state = State::Closing(outcome);
        Action::Append(record("closed"))
    }
}

/// Whether the program folder and the service are ours to change. `redirected` says whether the
/// folder, or its data folder, is a link.
pub fn check_owner(kind: Kind, facts: &Facts, redirected: Fact<bool>) -> Result<(), Refusal> {
    let service = facts.service.as_ref().map_err(|_| Refusal::Unreadable)?;
    if let Some(service) = service {
        if !is_owned(facts, service) {
            return Err(Refusal::ForeignService);
        }
        if kind == Kind::Install && !is_local_service(service) {
            return Err(Refusal::WrongAccount);
        }
    }
    match redirected {
        Ok(false) => Ok(()),
        Ok(true) => Err(Refusal::Redirected),
        Err(Unreadable) => Err(Refusal::Unreadable),
    }
}

const EARLIER: [(Earlier, &str); 3] = [
    (Earlier::Absent, "absent"),
    (Earlier::Stopped, "stopped"),
    (Earlier::Running, "running"),
];

fn format_begin(id: &str, kind: Kind, before: Before) -> String {
    let earlier = |value| {
        let found = EARLIER.iter().find(|(earlier, _)| *earlier == value);
        found.map_or("", |(_, name)| name)
    };
    let present = |value| if value { "present" } else { "absent" };
    format!(
        "begin {id} {} service={} legacy={} tray={} program={} config={}",
        kind.name(),
        earlier(before.service),
        earlier(before.legacy),
        earlier(before.tray),
        present(before.program),
        present(before.config)
    )
}

fn parse_begin(line: &str) -> Option<(&str, Kind, Before)> {
    let mut words = line.split(' ');
    if words.next()? != "begin" {
        return None;
    }
    let id = words.next().filter(|id| is_id(id))?;
    let name = words.next()?;
    let kind = [Kind::Install, Kind::Remove]
        .into_iter()
        .find(|kind| kind.name() == name)?;
    let mut value = |key: &str| words.next()?.strip_prefix(key)?.strip_prefix('=');
    let earlier = |name: &str| {
        let found = EARLIER.iter().find(|(_, text)| *text == name);
        found.map(|&(earlier, _)| earlier)
    };
    let present = |name: &str| match name {
        "present" => Some(true),
        "absent" => Some(false),
        _ => None,
    };
    let before = Before {
        service: earlier(value("service")?)?,
        legacy: earlier(value("legacy")?)?,
        tray: earlier(value("tray")?)?,
        program: present(value("program")?)?,
        config: present(value("config")?)?,
    };
    words.next().is_none().then_some((id, kind, before))
}

/// Whether a text can name an operation.
pub fn is_id(id: &str) -> bool {
    (1..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}
