//! A harmless service with the real pipe and service code, and clients that try to break it.
//! It has its own name and touches only its journal: no routes, no ports.
//!
//! `service <name> <pipe> <journal> <owner-sid> <caller-sid>...` runs under Windows' control.
//! `fail <name> <before|after> <error|panic>` is a service that breaks around the moment it is ready.
//! `hosts <apply|remove> <file>` runs the product's hosts code for Discord and Roblox.
//! `call <name> <pipe> <id> <refresh|start|stop> <revision>` sends one command.
//! `stale|blocked|half|watch <name> <pipe>` and `fake <pipe>` misbehave or observe.
//! Every result is one line of JSON.

use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use tokio::net::windows::named_pipe::ServerOptions;
use tokio::sync::broadcast;
use tokio::time::sleep;
use vk_windows::pipe::{Client, ConnectError, Host, Owner, Security};
use vk_windows::{routing, service};
use vk_wire::v1::{
    self, command::Action, event::Payload, host_frame::Kind, reply::Result as Answer,
};

type Outcome = Result<(), Box<dyn std::error::Error>>;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let outcome = match args.as_slice() {
        ["service", name, pipe, journal, owner, callers @ ..] => {
            run_service(name, pipe, journal, owner, callers).map_err(Into::into)
        }
        ["hosts", action, file] => change_hosts(action, Path::new(file)),
        ["fail", name, phase, kind] => run_failing(name, phase, kind).map_err(Into::into),
        [role, rest @ ..] => tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(Into::into)
            .and_then(|runtime| runtime.block_on(client_role(role, rest))),
        [] => Err("no role".into()),
    };
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            print(json!({ "error": error.to_string() }));
            ExitCode::FAILURE
        }
    }
}

fn print(line: Value) {
    let mut out = io::stdout().lock();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

fn new_epoch() -> String {
    let started = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    format!("{}-{:x}", std::process::id(), started.as_nanos())
}

// The service

fn run_service(
    name: &str,
    pipe: &str,
    journal: &str,
    owner: &str,
    callers: &[&str],
) -> io::Result<()> {
    let epoch = new_epoch();
    let host = Host {
        pipe: pipe.into(),
        security: Security::new(owner, callers)?,
        hello: vk_wire::hello("owner-test", &epoch),
        client: None,
    };
    let (events, _) = broadcast::channel(64);
    let journal = Journal::open(Path::new(journal))?;
    let state = State {
        epoch,
        seq: 0,
        journal,
        events: events.clone(),
    };
    service::run(name, move |running| {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let stop = running.stop.clone();
        runtime.block_on(host.serve(state, events, stop, || running.ready()))
    })
}

fn change_hosts(action: &str, file: &Path) -> Outcome {
    use vk_core::services::Service;
    let result = match action {
        "apply" => routing::apply(
            file,
            &[Service::Discord, Service::Roblox],
            "2026-01-01 00:00",
        )
        .map(|_| ()),
        _ => routing::remove(file).map(|_| ()),
    };
    match result {
        Ok(()) => print(json!({ "hosts": action })),
        Err(error) => return Err(format!("{error:?}").into()),
    }
    Ok(())
}

fn run_failing(name: &str, phase: &str, kind: &str) -> io::Result<()> {
    let (after, panics) = (phase == "after", kind == "panic");
    service::run(name, move |running| {
        if after {
            running.ready();
            std::thread::sleep(Duration::from_secs(2));
        }
        if panics {
            panic!("planned");
        }
        Err(io::Error::other("planned"))
    })
}

/// Each line is one committed command. Writing the line is the commit, so a command that is
/// sent again after a crash is found here and not run twice.
struct Journal {
    file: File,
    /// Command id to what it asked for and the revision it produced.
    done: HashMap<String, (Value, u64)>,
    running: bool,
}

impl Journal {
    fn open(path: &Path) -> io::Result<Self> {
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)?;
        let mut text = String::new();
        file.read_to_string(&mut text)?;
        // A crash can leave half a line, which was never confirmed to anyone.
        let whole = text.rfind('\n').map_or(0, |end| end + 1);
        file.set_len(whole as u64)?;
        io::Seek::seek(&mut file, io::SeekFrom::End(0))?;
        let mut journal = Self {
            file,
            done: HashMap::new(),
            running: false,
        };
        for line in text[..whole].lines() {
            let entry: Value = serde_json::from_str(line)?;
            journal.remember(&entry);
        }
        Ok(journal)
    }

    fn remember(&mut self, entry: &Value) {
        let id = entry["id"].as_str().unwrap_or_default().to_owned();
        self.running = entry["request"]["action"] == "start";
        self.done
            .insert(id, (entry["request"].clone(), self.revision() + 1));
    }

    fn revision(&self) -> u64 {
        self.done.len() as u64
    }

    fn commit(&mut self, id: &str, request: Value) -> io::Result<()> {
        let entry = json!({ "id": id, "request": request });
        self.file.write_all(format!("{entry}\n").as_bytes())?;
        self.file.sync_all()?;
        self.remember(&entry);
        Ok(())
    }
}

struct State {
    epoch: String,
    seq: u64,
    journal: Journal,
    events: broadcast::Sender<v1::Event>,
}

impl State {
    fn snapshot(&mut self) -> v1::Snapshot {
        self.seq += 1;
        let phase = if self.journal.running {
            v1::Phase::Running
        } else {
            v1::Phase::Stopped
        };
        v1::Snapshot {
            epoch: self.epoch.clone(),
            seq: self.seq,
            revision: self.journal.revision(),
            phase: phase.into(),
            ..Default::default()
        }
    }

    fn change(&mut self, id: &str, action: &str, expected: u64) -> Answer {
        let request = json!({ "action": action, "expected": expected });
        let accepted = |revision| {
            Answer::Accepted(v1::Accepted {
                operation_id: format!("op{revision}"),
            })
        };
        let last_revision = self.journal.revision();
        let refuse = |code: v1::ErrorCode| {
            Answer::Failure(v1::Failure {
                code: code.into(),
                last_revision,
                ..Default::default()
            })
        };
        match self.journal.done.get(id) {
            Some((same, revision)) if *same == request => return accepted(*revision),
            Some(_) => return refuse(v1::ErrorCode::DuplicateId),
            None if expected != last_revision => return refuse(v1::ErrorCode::StaleRevision),
            None => {}
        }
        if self.journal.commit(id, request).is_err() {
            return refuse(v1::ErrorCode::Internal);
        }
        if id.starts_with("crash-") {
            // The worst moment: committed, but nobody was told.
            std::process::abort();
        }
        let confirmed = self.snapshot();
        let event = v1::Event {
            epoch: self.epoch.clone(),
            seq: confirmed.seq,
            operation_id: format!("op{}", confirmed.revision),
            payload: Some(Payload::Confirmed(Box::new(confirmed))),
        };
        let _ = self.events.send(event);
        accepted(self.journal.revision())
    }
}

impl Owner for State {
    fn handle(&mut self, command: v1::Command) -> v1::Reply {
        let result = match command.action {
            Some(Action::RefreshStatus(_)) => Answer::Snapshot(self.snapshot()),
            Some(Action::Start(_)) => self.change(&command.id, "start", command.expected_revision),
            Some(Action::Stop(_)) => self.change(&command.id, "stop", command.expected_revision),
            _ => Answer::Failure(v1::Failure {
                code: v1::ErrorCode::Unsupported.into(),
                ..Default::default()
            }),
        };
        v1::Reply {
            command_id: command.id,
            result: Some(result),
        }
    }
}

// The clients

async fn client_role(role: &str, args: &[&str]) -> Outcome {
    match (role, args) {
        ("call", [name, pipe, id, action, revision]) => {
            call(name, pipe, id, action, revision.parse()?).await
        }
        ("stale", [name, pipe]) => stale(name, pipe).await,
        ("blocked", [name, pipe]) => blocked(name, pipe).await,
        ("half", [name, pipe]) => half(name, pipe).await,
        ("watch", [name, pipe]) => watch(name, pipe).await,
        ("fake", [pipe]) => fake(pipe).await,
        _ => Err("unknown role or arguments".into()),
    }
}

/// The service runs from this same file.
fn service_pid(name: &str) -> Result<u32, Box<dyn std::error::Error>> {
    let exe = std::env::current_exe()?;
    service::running_pid(name, &exe).ok_or_else(|| "the service is not running".into())
}

async fn connect(name: &str, pipe: &str) -> Result<Client, Box<dyn std::error::Error>> {
    Ok(Client::connect(
        pipe,
        service_pid(name)?,
        &vk_wire::hello("owner-test-client", ""),
    )
    .await?)
}

fn command(id: &str, action: &str, expected_revision: u64) -> v1::Command {
    let action = match action {
        "start" => Action::Start(v1::Start {}),
        "stop" => Action::Stop(v1::Stop {}),
        _ => Action::RefreshStatus(v1::RefreshStatus {}),
    };
    v1::Command {
        id: id.into(),
        expected_revision,
        action: Some(action),
    }
}

fn describe(kind: &Kind) -> Value {
    let snapshot = |s: &v1::Snapshot| json!({ "seq": s.seq, "revision": s.revision, "phase": s.phase().as_str_name() });
    match kind {
        Kind::Event(event) => match &event.payload {
            Some(Payload::Confirmed(state)) => {
                json!({ "event": event.operation_id, "confirmed": snapshot(state) })
            }
            _ => json!({ "event": event.operation_id }),
        },
        Kind::Reply(reply) => match &reply.result {
            Some(Answer::Snapshot(state)) => {
                json!({ "reply": reply.command_id, "snapshot": snapshot(state) })
            }
            Some(Answer::Accepted(accepted)) => {
                json!({ "reply": reply.command_id, "accepted": accepted.operation_id })
            }
            Some(Answer::Failure(failure)) => json!({
                "reply": reply.command_id, "failure": failure.code().as_str_name(),
                "field": failure.field, "last_revision": failure.last_revision,
            }),
            _ => json!({ "reply": reply.command_id }),
        },
    }
}

async fn call(name: &str, pipe: &str, id: &str, action: &str, revision: u64) -> Outcome {
    let mut client = connect(name, pipe).await?;
    client.send(&command(id, action, revision)).await?;
    while let Some(kind) = client.next().await? {
        if matches!(&kind, Kind::Reply(reply) if reply.command_id == id) {
            print(describe(&kind));
            return Ok(());
        }
    }
    Err("the service closed the pipe before it replied".into())
}

/// Speaks a protocol from the future. Only the first frame differs, so the check is the host's.
async fn stale(name: &str, pipe: &str) -> Outcome {
    let mut hello = vk_wire::hello("owner-test-client", "");
    hello.protocol_major += 1;
    match Client::connect(pipe, service_pid(name)?, &hello).await {
        Err(ConnectError::Version(reply)) => {
            print(describe(&Kind::Reply(*reply)));
            Ok(())
        }
        Err(error) => Err(error.into()),
        Ok(_) => Err("a stale client was let in".into()),
    }
}

/// Keeps asking and never reads the answers.
async fn blocked(name: &str, pipe: &str) -> Outcome {
    let mut client = connect(name, pipe).await?;
    let started = Instant::now();
    let mut sent = 0u32;
    while started.elapsed() < Duration::from_secs(60) {
        if client
            .send(&command(&format!("blocked-{sent}"), "refresh", 0))
            .await
            .is_err()
        {
            print(
                json!({ "cut_off_after_ms": started.elapsed().as_millis() as u64, "sent": sent }),
            );
            return Ok(());
        }
        sent += 1;
    }
    Err("the service let a blocked reader stay".into())
}

/// Says nothing after connecting, which must not hold a place for long.
async fn half(name: &str, pipe: &str) -> Outcome {
    service_pid(name)?;
    let mut raw = tokio::net::windows::named_pipe::ClientOptions::new()
        .write(false)
        .open(pipe)?;
    let started = Instant::now();
    let mut byte = [0];
    let end = tokio::io::AsyncReadExt::read(&mut raw, &mut byte).await;
    let closed = matches!(end, Ok(0) | Err(_));
    print(json!({ "closed": closed, "after_ms": started.elapsed().as_millis() as u64 }));
    Ok(())
}

/// Stays connected for as long as it is allowed to live and reconnects after every loss.
async fn watch(name: &str, pipe: &str) -> Outcome {
    let mut wait = Duration::from_millis(100);
    loop {
        match connect(name, pipe).await {
            Err(error) => {
                print(json!({ "waiting": error.to_string() }));
                sleep(wait).await;
                wait = (wait * 2).min(Duration::from_secs(5));
            }
            Ok(mut client) => {
                wait = Duration::from_millis(100);
                print(json!({ "connected": client.host.epoch }));
                let _ = client.send(&command("watch", "refresh", 0)).await;
                while let Ok(Some(kind)) = client.next().await {
                    print(describe(&kind));
                }
                print(json!({ "lost": client.host.epoch }));
            }
        }
    }
}

/// Takes the service's pipe name, then reports whether a client sent it anything.
async fn fake(pipe: &str) -> Outcome {
    let mut server = ServerOptions::new()
        .first_pipe_instance(true)
        .create(pipe)?;
    print(json!({ "fake": "listening" }));
    server.connect().await?;
    let mut received = Vec::new();
    let _ = tokio::io::AsyncReadExt::read_to_end(&mut server, &mut received).await;
    print(json!({ "fake": "client left", "received_bytes": received.len() }));
    Ok(())
}
