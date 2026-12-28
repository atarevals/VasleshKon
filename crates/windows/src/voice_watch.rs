//! Only appended Discord connection events from the current service session count.
use crate::{
    backend::record,
    observe::WindowsObserver,
    service::running_pid,
    voice::{Driver, ports},
};
use std::{
    collections::HashMap,
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    net::SocketAddrV4,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant, SystemTime},
};
use vk_core::{config::ServiceConfig, services::Service, voice::Fallback};

const TICK: Duration = Duration::from_millis(450);

pub(crate) struct Worker {
    stop: Arc<AtomicBool>,
    join: Option<thread::JoinHandle<()>>,
}
impl Worker {
    fn spawn(job: impl FnOnce(Arc<AtomicBool>) + Send + 'static) -> io::Result<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let join = thread::Builder::new()
            .name("vk-media".into())
            .spawn(move || job(flag))?;
        Ok(Self {
            stop,
            join: Some(join),
        })
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(t) = self.join.take() {
            let _ = t.join();
        }
    }
}

#[derive(Default)]
struct Tail {
    pos: u64,
    created: Option<SystemTime>,
    pending: Vec<u8>,
}
impl Tail {
    fn at_end(path: &Path) -> Self {
        let Ok(meta) = path.metadata() else {
            return Self::default();
        };
        Self {
            pos: meta.len(),
            created: meta.created().ok(),
            pending: vec![],
        }
    }

    fn update(&mut self, path: &Path, events: &mut Fallback) -> io::Result<()> {
        let mut f = File::open(path)?;
        let meta = f.metadata()?;
        if !meta.is_file() {
            return Err(io::Error::other("Unexpected Discord log type"));
        }
        if meta.len() < self.pos || self.created != meta.created().ok() {
            self.created = meta.created().ok();
            self.pos = 0;
            self.pending.clear();
        }
        if meta.len() == self.pos {
            return Ok(());
        }
        f.seek(SeekFrom::Start(self.pos))?;
        self.pos += f.take(256 * 1024).read_to_end(&mut self.pending)? as u64;
        if let Some(last) = self.pending.iter().rposition(|&v| v == b'\n') {
            for line in String::from_utf8_lossy(&self.pending[..=last]).lines() {
                events.feed(line);
            }
            self.pending.drain(..=last);
        }
        if self.pending.len() > 16384 {
            self.pending.clear()
        }
        Ok(())
    }
}

fn monitor_peer(peer: SocketAddrV4, stop: Arc<AtomicBool>, data: &Path) {
    let driver = match Driver::load().and_then(|d| {
        d.check()?;
        Ok(d)
    }) {
        Ok(d) => d,
        Err(e) => {
            record(data, &format!("Discord media fallback unavailable: {e}"));
            return;
        }
    };
    let mut announced = false;
    let mut retry = Instant::now();
    while !stop.load(Ordering::Acquire) {
        if Instant::now() >= retry
            && let Ok(list) = ports()
            && !list.is_empty()
        {
            if !announced {
                record(
                    data,
                    "Discord media route failed. Trying normal packet priority for this destination.",
                );
                announced = true;
            }
            match driver.run_until(peer, list, || stop.load(Ordering::Acquire)) {
                Ok(n) => {
                    if n > 0 {
                        record(
                            data,
                            &format!("Discord media: normalized priority on {n} packets."),
                        );
                    }
                }
                Err(e) => {
                    record(data, &format!("Discord priority filter unavailable: {e}"));
                    retry = Instant::now() + Duration::from_secs(30);
                }
            }
        }
        if !stop.load(Ordering::Acquire) {
            thread::sleep(TICK);
        }
    }
}

fn service_pid(w: &WindowsObserver) -> Option<u32> {
    running_pid(
        &w.service_name,
        &w.install_dir.join("VasleshKon-service.exe"),
    )
}
fn selected(w: &WindowsObserver) -> bool {
    std::fs::read(w.install_dir.join("service.conf"))
        .ok()
        .and_then(|v| ServiceConfig::parse_bytes(&v).ok())
        .is_some_and(|c| c.services.contains(&Service::Discord))
}

fn watch(w: &WindowsObserver, stop: &AtomicBool, one_run: bool) {
    let Some(base) = std::env::var_os("APPDATA") else {
        return;
    };
    let path = PathBuf::from(base).join(r"discord\logs\discord-webrtc_0");
    let data = w.install_dir.join("Data");
    let mut pid = None;
    let mut tail = Tail::default();
    let mut events = Fallback::default();
    let mut workers: HashMap<SocketAddrV4, Worker> = HashMap::new();
    let mut enabled = false;
    while !stop.load(Ordering::Acquire) {
        let current = service_pid(w);
        if one_run && (current.is_none() || pid.is_some() && pid != current) {
            break;
        }
        if current != pid {
            workers.clear();
            pid = current;
            enabled = pid.is_some() && selected(w);
            events = Fallback::default();
            if enabled {
                tail = Tail::at_end(&path);
            }
        }
        if enabled && tail.update(&path, &mut events).is_ok() {
            let wanted = events.targets();
            workers.retain(|p, _| wanted.contains(p));
            for peer in wanted {
                if let std::collections::hash_map::Entry::Vacant(e) = workers.entry(peer) {
                    let folder = data.clone();
                    if let Ok(handle) = Worker::spawn(move |flag| monitor_peer(peer, flag, &folder))
                    {
                        e.insert(handle);
                    }
                }
            }
        }
        thread::sleep(TICK);
    }
}

pub(crate) fn watch_desktop(user: &str) -> Option<Worker> {
    // SAFETY: GetCurrentProcess returns the pseudo-handle for this helper.
    let own = crate::setup::user_of(unsafe {
        windows_sys::Win32::System::Threading::GetCurrentProcess()
    })
    .ok()?;
    if own != user {
        return None;
    }
    let observer = WindowsObserver::from_env().ok()?;
    Worker::spawn(move |stop| watch(&observer, &stop, false)).ok()
}

pub fn watch_cli() -> io::Result<()> {
    if !crate::setup::is_elevated()? {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let observer = WindowsObserver::from_env().map_err(io::Error::other)?;
    watch(&observer, &AtomicBool::new(false), true);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stale_events_and_partial_lines_do_not_start_filters() {
        let path = std::env::temp_dir().join(format!("media-tail-{:x}", crate::setup::random()));
        let event = "Ping timeout from: 1.1.1.1:19335, seq: ";
        std::fs::write(&path, format!("{event}1\n{event}2\n")).unwrap();
        let mut tail = Tail::at_end(&path);
        let mut events = Fallback::default();
        tail.update(&path, &mut events).unwrap();
        assert!(events.targets().is_empty());
        use std::io::Write;
        let mut log = File::options().append(true).open(&path).unwrap();
        write!(log, "{event}3\n{event}").unwrap();
        tail.update(&path, &mut events).unwrap();
        assert!(events.targets().is_empty());
        writeln!(log, "4").unwrap();
        tail.update(&path, &mut events).unwrap();
        assert_eq!(events.targets().len(), 1);
    }
}
