//! The other replies and events, built from core types.

use vk_core::{
    config::{Dns, Mode},
    draft::{Draft, DraftState, Problem, Setup},
    links::Link,
    log::View,
    preflight::Step,
    services::Service,
};

use crate::snapshot::to_service;
use crate::v1;

/// Every choice this build offers, in display order. The state owner fills `version`.
pub fn catalog() -> v1::Catalog {
    let defaults = Draft::default();
    v1::Catalog {
        services: Service::ALL.map(|s| to_service(s).into()).into(),
        modes: Mode::ALL.iter().map(|mode| mode.name().into()).collect(),
        dns: Dns::ALL.iter().map(|dns| dns.name().into()).collect(),
        defaults: Some(v1::Draft {
            services: defaults
                .services
                .iter()
                .map(|&s| to_service(s).into())
                .collect(),
            mode: defaults.mode,
            dns: defaults.dns,
            bridge: defaults.bridge,
            tray: defaults.tray,
            manual_connect: defaults.manual_connect,
            problems_only_log: defaults.problems_only_log,
        }),
        version: String::new(),
    }
}

/// `None` when the link is unspecified or unknown.
pub fn from_link(link: v1::Link) -> Option<Link> {
    match link {
        v1::Link::Unspecified => None,
        v1::Link::Repository => Some(Link::Repository),
        v1::Link::Question => Some(Link::Question),
        v1::Link::ConnectionIssue => Some(Link::ConnectionIssue),
        v1::Link::LatestRelease => Some(Link::LatestRelease),
    }
}

/// `None` when a service is unspecified or unknown. A repeated one counts once.
pub fn from_draft(draft: v1::Draft) -> Option<Draft> {
    let v1::Draft {
        services,
        mode,
        dns,
        bridge,
        tray,
        manual_connect,
        problems_only_log,
    } = draft;
    let mut chosen = Vec::new();
    for value in services {
        let service = Service::ALL
            .into_iter()
            .find(|&s| to_service(s) as i32 == value)?;
        if !chosen.contains(&service) {
            chosen.push(service);
        }
    }
    Some(Draft {
        services: chosen,
        mode,
        dns,
        bridge,
        tray,
        manual_connect,
        problems_only_log,
    })
}

pub fn to_draft_state(state: DraftState) -> v1::DraftState {
    let DraftState {
        problem,
        setup,
        changed,
        restarts_discord,
    } = state;
    let problem = match problem {
        None => v1::ErrorCode::Unspecified,
        Some(Problem::NoService | Problem::UnknownChoice) => v1::ErrorCode::InvalidSelection,
        Some(Problem::UnreadableState) => v1::ErrorCode::ServiceUnavailable,
        Some(Problem::UnreadableConfig) => v1::ErrorCode::ConfigInvalid,
    };
    let setup = match setup {
        None => v1::SetupAction::Unspecified,
        Some(Setup::Install) => v1::SetupAction::Install,
        Some(Setup::Repair) => v1::SetupAction::Repair,
        Some(Setup::Apply) => v1::SetupAction::Apply,
    };
    v1::DraftState {
        problem: problem.into(),
        setup: setup.into(),
        changed: changed.into_iter().map(Into::into).collect(),
        restarts_discord,
    }
}

/// One printed or logged line. Its `[+]`, `[i]`, `[!]` or `#` marker becomes the severity.
pub fn to_line(time: &str, text: &str) -> v1::Line {
    let marked = [
        ("[+] ", v1::Severity::Good),
        ("[i] ", v1::Severity::Info),
        ("[!] ", v1::Severity::Bad),
        ("# ", v1::Severity::Heading),
    ]
    .into_iter()
    .find_map(|(marker, severity)| Some((severity, text.strip_prefix(marker)?)));
    let (severity, text) = marked.unwrap_or((v1::Severity::Info, text));
    v1::Line {
        severity: severity.into(),
        time: time.into(),
        text: text.into(),
    }
}

pub fn to_log_view(view: View) -> v1::LogView {
    let View { rows, summary } = view;
    v1::LogView {
        rows: rows
            .iter()
            .map(|row| to_line(&row.time, &row.text))
            .collect(),
        summary,
    }
}

/// The question a preflight step puts to the user, naming exactly what a yes would stop.
pub fn to_question(id: &str, step: &Step) -> Option<v1::Question> {
    let (kind, names) = match step {
        Step::AskConflicts(conflicts) => {
            let mut names: Vec<String> = Vec::new();
            // One without a target is never stopped, so a yes does not cover it.
            for conflict in conflicts.iter().filter(|c| c.target.is_some()) {
                if !names.contains(&conflict.name) {
                    names.push(conflict.name.clone());
                }
            }
            (v1::QuestionKind::Conflicts, names)
        }
        Step::AskPort(owner) => match &owner.service {
            Some(service) => (v1::QuestionKind::PortService, vec![service.clone()]),
            None => (v1::QuestionKind::PortProgram, vec![owner.name.clone()]),
        },
        Step::Refuse { .. }
        | Step::Cancelled
        | Step::StopConflicts(_)
        | Step::StopPort(_)
        | Step::Go => return None,
    };
    Some(v1::Question {
        id: id.into(),
        kind: kind.into(),
        names,
    })
}
