//! The local pipe between the service and its clients. `vk-wire` decides what the bytes mean.

use std::ffi::c_void;
use std::fmt;
use std::fs::OpenOptions;
use std::io::{self, ErrorKind};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, IntoRawHandle};
use std::ptr::null_mut;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use prost::Message;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::windows::named_pipe::{NamedPipeClient, NamedPipeServer, ServerOptions};
use tokio::sync::{Semaphore, broadcast, watch};
use tokio::task::JoinSet;
use tokio::time::{Instant, sleep, timeout};
use vk_wire::v1::{self, host_frame::Kind};
use vk_wire::{
    FrameReader, Peer, accept_hello, decode_command, decode_host_frame, encode_frame,
    encode_host_frame,
};
use windows_sys::Win32::Foundation::{ERROR_PIPE_BUSY, LocalFree};
use windows_sys::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_OVERLAPPED, SECURITY_IDENTIFICATION};
use windows_sys::Win32::System::Pipes::{GetNamedPipeClientProcessId, GetNamedPipeServerProcessId};

pub const MAX_CLIENTS: usize = 8;
/// How long the other end may take to finish a frame, answer a `Hello` or drain a write.
pub const PEER_TIMEOUT: Duration = Duration::from_secs(5);

/// Read and write, without `FILE_CREATE_PIPE_INSTANCE`. `GENERIC_WRITE` would ask for that too.
const CALLER_RIGHTS: u32 = 0x0012_019b;

/// Who may own the pipe and who may call it. The kernel checks this when a client opens it.
pub struct Security(*mut c_void);

// SAFETY: the descriptor is a heap block that nothing changes after `new`.
unsafe impl Send for Security {}

impl Security {
    /// `owner` is the only SID that can create the pipe's instances, so use the service's own
    /// SID and not its shared account.
    pub fn new(owner: &str, callers: &[&str]) -> io::Result<Self> {
        let is_sid = |sid: &str| {
            sid.strip_prefix("S-1-")
                .is_some_and(|rest| rest.bytes().all(|b| b.is_ascii_digit() || b == b'-'))
        };
        if !is_sid(owner) || !callers.iter().all(|sid| is_sid(sid)) {
            return Err(io::Error::new(ErrorKind::InvalidInput, "not a SID"));
        }
        // OW: without it the account that owns the object could rewrite this list.
        let mut sddl = format!("D:P(D;;FA;;;NU)(A;;RC;;;OW)(A;;FA;;;{owner})");
        for caller in callers {
            sddl += &format!("(A;;{CALLER_RIGHTS:#x};;;{caller})");
        }
        let sddl: Vec<u16> = sddl.encode_utf16().chain([0]).collect();
        let mut descriptor = null_mut();
        // SAFETY: the text is null-terminated and the output is a valid pointer.
        let ok = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                null_mut(),
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(descriptor))
    }
}

impl Drop for Security {
    fn drop(&mut self) {
        // SAFETY: this value owns the block, which the system allocated with LocalAlloc.
        unsafe { LocalFree(self.0) };
    }
}

/// Holds the state behind the pipe. Commands from all clients arrive one at a time.
pub trait Owner: Send + 'static {
    fn handle(&mut self, command: v1::Command) -> v1::Reply;
}

pub struct Host {
    pub pipe: String,
    pub security: Security,
    pub hello: v1::Hello,
    /// The only process that may call. `None` leaves it to `security`.
    pub client: Option<u32>,
}

impl Host {
    fn is_expected(&self, pipe: &NamedPipeServer) -> bool {
        let Some(expected) = self.client else {
            return true;
        };
        let mut pid = 0;
        // SAFETY: the handle is open and the output is a valid pointer.
        let known = unsafe { GetNamedPipeClientProcessId(pipe.as_raw_handle(), &mut pid) } != 0;
        known && pid == expected
    }

    fn instance(&self, first: bool) -> io::Result<NamedPipeServer> {
        let mut attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: self.security.0,
            bInheritHandle: 0,
        };
        // SAFETY: the attributes and the descriptor they point to outlive the call.
        unsafe {
            ServerOptions::new()
                .first_pipe_instance(first)
                .reject_remote_clients(true)
                .create_with_security_attributes_raw(&self.pipe, (&raw mut attributes).cast())
        }
    }

    /// Runs until `stop` turns true. Fails at once if the pipe already has an owner.
    pub async fn serve<O: Owner>(
        self,
        owner: O,
        events: broadcast::Sender<v1::Event>,
        mut stop: watch::Receiver<bool>,
        ready: impl FnOnce(),
    ) -> io::Result<()> {
        let mut listening = self.instance(true)?;
        ready();
        let owner = Arc::new(Mutex::new(owner));
        let slots = Arc::new(Semaphore::new(MAX_CLIENTS));
        let mut clients = JoinSet::new();
        loop {
            let connected = tokio::select! {
                connected = listening.connect() => connected,
                _ = stop.wait_for(|stop| *stop) => return Ok(()),
            };
            // Made before the old one can close, so the name is never free for someone else.
            let mut pipe = std::mem::replace(&mut listening, self.instance(false)?);
            while clients.try_join_next().is_some() {}
            // A client that is already gone, or one too many, is dropped here.
            let (Ok(()), Ok(slot)) = (connected, slots.clone().try_acquire_owned()) else {
                continue;
            };
            if !self.is_expected(&pipe) {
                continue;
            }
            let (hello, owner, events) = (self.hello.clone(), owner.clone(), events.subscribe());
            clients.spawn(async move {
                if converse(&mut pipe, &hello, &owner, events).await.is_err() {
                    // A write that the client never reads would otherwise keep the pipe open.
                    let _ = pipe.disconnect();
                }
                drop((pipe, slot));
            });
        }
    }
}

async fn converse<O: Owner>(
    pipe: &mut NamedPipeServer,
    hello: &v1::Hello,
    owner: &Mutex<O>,
    mut events: broadcast::Receiver<v1::Event>,
) -> io::Result<()> {
    let mut frames = Frames::default();
    let Some(first) = timeout(PEER_TIMEOUT, frames.next(pipe)).await?? else {
        return Ok(());
    };
    send(pipe, &hello.encode_to_vec()).await?;
    if let Err(refusal) = accept_hello(hello, &first) {
        return send(pipe, &encode_host_frame(Kind::Reply(*refusal))).await;
    }
    loop {
        let kind = tokio::select! {
            frame = frames.next(pipe) => {
                let Some(frame) = frame? else { return Ok(()) };
                Kind::Reply(match decode_command(&frame) {
                    // A panic in one command must not lock everyone out.
                    Ok(command) => owner.lock().unwrap_or_else(PoisonError::into_inner).handle(command),
                    Err(refusal) => *refusal,
                })
            }
            event = events.recv() => match event {
                Ok(event) => Kind::Event(event),
                // The client sees the gap in `seq` and asks for a snapshot.
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => return Ok(()),
            },
        };
        // Nothing is read while this waits, so a client that stops reading cannot queue work.
        send(pipe, &encode_host_frame(kind)).await?;
    }
}

async fn send(pipe: &mut (impl AsyncWrite + Unpin), body: &[u8]) -> io::Result<()> {
    let frame = encode_frame(body).map_err(io::Error::other)?;
    timeout(PEER_TIMEOUT, pipe.write_all(&frame)).await?
}

/// Splits a pipe into frames. Dropping `next` halfway loses nothing.
struct Frames {
    reader: FrameReader,
    buffer: Box<[u8; 4096]>,
    start: usize,
    end: usize,
}

impl Default for Frames {
    fn default() -> Self {
        Self {
            reader: FrameReader::default(),
            buffer: Box::new([0; 4096]),
            start: 0,
            end: 0,
        }
    }
}

impl Frames {
    /// `None` when the other end closed the pipe between two frames.
    async fn next(&mut self, pipe: &mut (impl AsyncRead + Unpin)) -> io::Result<Option<Vec<u8>>> {
        let invalid = |error| io::Error::new(ErrorKind::InvalidData, error);
        loop {
            while self.start < self.end {
                let mut rest = &self.buffer[self.start..self.end];
                let frame = self.reader.read(&mut rest).map_err(invalid)?;
                self.start = self.end - rest.len();
                if frame.is_some() {
                    return Ok(frame);
                }
            }
            let inside_frame = self.reader.finish().is_err();
            let read = pipe.read(&mut self.buffer[..]);
            let read = match inside_frame {
                true => timeout(PEER_TIMEOUT, read).await?,
                false => read.await,
            };
            (self.start, self.end) = match read {
                Ok(count) => (0, count),
                Err(error) if error.kind() == ErrorKind::BrokenPipe => (0, 0),
                Err(error) => return Err(error),
            };
            if self.end == 0 {
                return self.reader.finish().map(|()| None).map_err(invalid);
            }
        }
    }
}

#[derive(Debug)]
pub enum ConnectError {
    /// Nothing listens on the pipe.
    Absent,
    /// This user may not call the service.
    Denied,
    /// Another process answers on the service's pipe. Nothing was sent to it.
    Impostor {
        pid: u32,
    },
    /// The service speaks another version. The reply is ready to show.
    Version(Box<v1::Reply>),
    Io(io::Error),
}

impl fmt::Display for ConnectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Absent => write!(f, "the service pipe does not exist"),
            Self::Denied => write!(f, "this user may not call the service"),
            Self::Impostor { pid } => write!(f, "process {pid} is not the service"),
            Self::Version(_) => write!(f, "the service speaks another version"),
            Self::Io(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for ConnectError {}

impl From<io::Error> for ConnectError {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            ErrorKind::NotFound => Self::Absent,
            ErrorKind::PermissionDenied => Self::Denied,
            _ => Self::Io(error),
        }
    }
}

#[derive(Debug)]
pub struct Client {
    pipe: NamedPipeClient,
    frames: Frames,
    pub host: Peer,
}

impl fmt::Debug for Frames {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.reader.fmt(f)
    }
}

impl Client {
    /// `host_pid` is the process that must own the pipe, from `service::running_pid`.
    pub async fn connect(
        pipe: &str,
        host_pid: u32,
        hello: &v1::Hello,
    ) -> Result<Self, ConnectError> {
        let give_up = Instant::now() + PEER_TIMEOUT;
        let file = loop {
            let opened = OpenOptions::new()
                .access_mode(CALLER_RIGHTS)
                .custom_flags(FILE_FLAG_OVERLAPPED)
                // The other end can learn who calls, but cannot act as the caller.
                .security_qos_flags(SECURITY_IDENTIFICATION)
                .open(pipe);
            match opened {
                Err(error)
                    if error.raw_os_error() == Some(ERROR_PIPE_BUSY as i32)
                        && Instant::now() < give_up =>
                {
                    sleep(Duration::from_millis(50)).await;
                }
                opened => break opened?,
            }
        };
        let mut pid = 0;
        // SAFETY: the handle is open and the output is a valid pointer.
        if unsafe { GetNamedPipeServerProcessId(file.as_raw_handle(), &mut pid) } == 0 {
            return Err(io::Error::last_os_error().into());
        }
        if pid != host_pid {
            return Err(ConnectError::Impostor { pid });
        }
        // SAFETY: an open pipe handle in overlapped mode, which the client takes over.
        let mut pipe = unsafe { NamedPipeClient::from_raw_handle(file.into_raw_handle()) }?;
        let mut frames = Frames::default();
        send(&mut pipe, &hello.encode_to_vec()).await?;
        let first = timeout(PEER_TIMEOUT, frames.next(&mut pipe))
            .await
            .map_err(io::Error::from)??
            .ok_or_else(|| io::Error::from(ErrorKind::UnexpectedEof))?;
        let host = accept_hello(hello, &first).map_err(ConnectError::Version)?;
        Ok(Self { pipe, frames, host })
    }

    pub async fn send(&mut self, command: &v1::Command) -> io::Result<()> {
        send(&mut self.pipe, &command.encode_to_vec()).await
    }

    /// The next reply or event. `None` when the service closed the pipe.
    pub async fn next(&mut self) -> io::Result<Option<Kind>> {
        let Some(frame) = self.frames.next(&mut self.pipe).await? else {
            return Ok(None);
        };
        decode_host_frame(&frame)
            .map(Some)
            .map_err(|_| io::Error::new(ErrorKind::InvalidData, "unreadable host frame"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};
    use vk_wire::v1::{command::Action, reply::Result as Answer};

    struct Echo;

    impl Owner for Echo {
        fn handle(&mut self, command: v1::Command) -> v1::Reply {
            v1::Reply {
                command_id: command.id,
                result: Some(Answer::Accepted(v1::Accepted::default())),
            }
        }
    }

    struct Running {
        pipe: String,
        events: broadcast::Sender<v1::Event>,
        stop: watch::Sender<bool>,
        task: tokio::task::JoinHandle<io::Result<()>>,
    }

    /// Everyone may call these pipes, and only this process knows their names.
    fn host(pipe: &str) -> Host {
        Host {
            pipe: pipe.into(),
            security: Security::new("S-1-1-0", &["S-1-1-0"]).unwrap(),
            hello: vk_wire::hello("host", "epoch-1"),
            client: None,
        }
    }

    async fn start() -> Running {
        start_for(None).await
    }

    async fn start_for(client: Option<u32>) -> Running {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let pipe = format!(r"\\.\pipe\vk-test-{}-{number}", std::process::id());
        let (events, _) = broadcast::channel(4);
        let (stop, stopped) = watch::channel(false);
        let (ready, is_ready) = tokio::sync::oneshot::channel();
        let host = Host {
            client,
            ..host(&pipe)
        };
        let serve = host.serve(Echo, events.clone(), stopped, || ready.send(()).unwrap());
        let task = tokio::spawn(serve);
        is_ready.await.unwrap();
        Running {
            pipe,
            events,
            stop,
            task,
        }
    }

    async fn connect(pipe: &str) -> Result<Client, ConnectError> {
        Client::connect(pipe, std::process::id(), &vk_wire::hello("client", "")).await
    }

    fn command(id: &str) -> v1::Command {
        v1::Command {
            id: id.into(),
            action: Some(Action::RefreshStatus(v1::RefreshStatus {})),
            ..Default::default()
        }
    }

    async fn ask(client: &mut Client, id: &str) -> bool {
        client.send(&command(id)).await.unwrap();
        matches!(client.next().await, Ok(Some(Kind::Reply(reply))) if reply.command_id == id)
    }

    #[tokio::test]
    async fn two_clients_get_their_own_replies_and_the_same_events() {
        let running = start().await;
        let mut one = connect(&running.pipe).await.unwrap();
        let mut two = connect(&running.pipe).await.unwrap();
        assert_eq!(one.host.epoch, "epoch-1");
        assert!(ask(&mut one, "a").await && ask(&mut two, "b").await);
        let event = v1::Event {
            seq: 7,
            ..Default::default()
        };
        running.events.send(event.clone()).unwrap();
        for client in [&mut one, &mut two] {
            assert_eq!(
                client.next().await.unwrap(),
                Some(Kind::Event(event.clone()))
            );
        }
    }

    #[tokio::test]
    async fn a_second_owner_is_refused_and_stop_frees_the_name() {
        let running = start().await;
        let (events, _) = broadcast::channel(1);
        let (_keep, stop) = watch::channel(false);
        let second = host(&running.pipe).serve(Echo, events, stop, || panic!("became ready"));
        assert_eq!(
            second.await.unwrap_err().kind(),
            ErrorKind::PermissionDenied
        );
        let mut client = connect(&running.pipe).await.unwrap();
        running.stop.send(true).unwrap();
        running.task.await.unwrap().unwrap();
        assert_eq!(client.next().await.unwrap(), None);
        drop(client);
        assert!(matches!(
            connect(&running.pipe).await,
            Err(ConnectError::Absent)
        ));
    }

    #[tokio::test]
    async fn a_pipe_of_another_process_gets_no_bytes() {
        let running = start().await;
        let hello = vk_wire::hello("client", "");
        let wrong = Client::connect(&running.pipe, 4, &hello).await;
        assert!(matches!(wrong, Err(ConnectError::Impostor { pid }) if pid == std::process::id()));
    }

    #[tokio::test]
    async fn only_the_expected_process_is_served() {
        let own = start_for(Some(std::process::id())).await;
        let mut client = connect(&own.pipe).await.unwrap();
        assert!(ask(&mut client, "a").await);
        // The host does not even say hello, and it keeps waiting for the right one.
        let other = start_for(Some(4)).await;
        for _ in 0..2 {
            assert!(matches!(
                connect(&other.pipe).await,
                Err(ConnectError::Io(_))
            ));
        }
        assert!(!other.task.is_finished());
    }

    #[tokio::test]
    async fn both_ends_refuse_another_protocol() {
        let running = start().await;
        let mut stale = vk_wire::hello("client", "");
        stale.protocol_major += 1;
        let refused = Client::connect(&running.pipe, std::process::id(), &stale).await;
        assert!(matches!(refused, Err(ConnectError::Version(_))));

        // The client above stops at the host's Hello, so read the host's own refusal by hand.
        let file = OpenOptions::new()
            .access_mode(CALLER_RIGHTS)
            .custom_flags(FILE_FLAG_OVERLAPPED)
            .open(&running.pipe)
            .unwrap();
        // SAFETY: an open pipe handle in overlapped mode, which the client takes over.
        let mut pipe = unsafe { NamedPipeClient::from_raw_handle(file.into_raw_handle()) }.unwrap();
        let mut frames = Frames::default();
        send(&mut pipe, &stale.encode_to_vec()).await.unwrap();
        frames.next(&mut pipe).await.unwrap().unwrap();
        let refusal = frames.next(&mut pipe).await.unwrap().unwrap();
        let Kind::Reply(reply) = decode_host_frame(&refusal).unwrap() else {
            panic!("not a reply")
        };
        assert!(matches!(reply.result, Some(Answer::Failure(f))
            if f.code() == v1::ErrorCode::IncompatibleVersion && f.field == "protocol_major"));
        assert_eq!(frames.next(&mut pipe).await.unwrap(), None);
    }

    #[tokio::test]
    async fn one_client_too_many_is_dropped_and_a_free_place_is_reused() {
        let running = start().await;
        let mut clients = Vec::new();
        for _ in 0..MAX_CLIENTS {
            clients.push(connect(&running.pipe).await.unwrap());
        }
        assert!(connect(&running.pipe).await.is_err());
        clients.pop();
        // The host notices the closed pipe a moment later.
        let give_up = Instant::now() + PEER_TIMEOUT;
        while connect(&running.pipe).await.is_err() {
            assert!(Instant::now() < give_up);
            sleep(Duration::from_millis(20)).await;
        }
    }

    #[tokio::test]
    async fn a_blocked_reader_is_cut_off_and_others_keep_working() {
        let running = start().await;
        let mut blocked = connect(&running.pipe).await.unwrap();
        let mut other = connect(&running.pipe).await.unwrap();
        let started = Instant::now();
        let mut sent = 0;
        while blocked.send(&command("never-read")).await.is_ok() {
            sent += 1;
            if sent % 64 == 0 {
                assert!(ask(&mut other, "ok").await);
            }
            assert!(started.elapsed() < PEER_TIMEOUT * 4, "still connected");
        }
        assert!(ask(&mut other, "after").await);
    }

    #[test]
    fn only_sids_reach_the_access_list() {
        for bad in ["BA", "S-1-1-0)(A;;FA;;;WD", ""] {
            assert!(Security::new("S-1-5-18", &[bad]).is_err(), "{bad}");
        }
    }
}
