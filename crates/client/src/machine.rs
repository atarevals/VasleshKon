//! What the read-only owner answers from besides the status facts.

use std::io;

use vk_core::{
    draft::Draft, health::Check, links::Link, ports::Observer, reports::Clock, services::Service,
};

use crate::operations::Diagnosis;

/// Checks this computer, giving each line to `print`. `None` once `print` returns false.
pub type SystemCheck = Box<dyn FnOnce(&mut dyn FnMut(&str) -> bool) -> Option<Vec<Check>> + Send>;

/// Every source that cannot be read is empty.
pub trait Machine: Observer + Send + Sync + 'static {
    /// The end of the proxy's log.
    fn log_tail(&self) -> Vec<u8> {
        Vec::new()
    }

    fn discord_logs(&self) -> Vec<String> {
        Vec::new()
    }

    fn clock(&self) -> Clock {
        Clock {
            unix_seconds: 0,
            offset_minutes: 0,
        }
    }

    fn windows_version(&self) -> String {
        String::new()
    }

    /// The tag of the latest release.
    fn latest_release(&self) -> Option<String> {
        None
    }

    /// A connection test of these services, ready to run on its own thread.
    fn diagnosis(&self, _services: Vec<Service>) -> Diagnosis {
        Box::new(|print| {
            print("[!] This build cannot test the connection.");
            Some(1)
        })
    }

    /// A check of Windows and the installation, ready to run on its own thread.
    fn system_check(&self) -> SystemCheck {
        Box::new(|_| Some(Vec::new()))
    }

    /// What a report says about this computer.
    fn about(&self) -> Vec<(&'static str, String)> {
        Vec::new()
    }

    /// Names to take out of every system report.
    fn private_names(&self) -> Vec<String> {
        Vec::new()
    }

    /// Whether everything goes away again when the user disconnects.
    fn portable(&self) -> bool {
        false
    }

    /// Keeps the choices of a portable copy beside it.
    fn remember(&self, _draft: &Draft) {}

    /// Shows a page in the user's browser.
    fn open(&self, _link: Link) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }
}

#[cfg(windows)]
mod windows {
    use std::fs::File;
    use std::io::{self, Read, Seek, SeekFrom};
    use std::path::{Path, PathBuf};
    use std::time::{SystemTime, UNIX_EPOCH};

    use vk_core::diagnose::media_report;
    use vk_core::draft::Draft;
    use vk_core::{config::Dns, links::Link, log::TAIL_BYTES, reports::Clock, services::Service};
    use vk_windows::diagnose::{self, Reach};
    use vk_windows::{control, health, helper, links, observe::WindowsObserver, updates};

    use super::{Machine, SystemCheck};
    use crate::operations::Diagnosis;

    /// Far more than the 400 lines a summary reads.
    const DISCORD_TAIL: u64 = 512 * 1024;
    /// As the `voice-check` command.
    const VOICE_TAIL: u64 = 2 * 1024 * 1024;

    impl Machine for WindowsObserver {
        fn latest_release(&self) -> Option<String> {
            updates::latest_tag(crate::current_release())
        }

        fn diagnosis(&self, services: Vec<Service>) -> Diagnosis {
            // As the script's folders: beside the installed service, or beside this program.
            let own = std::env::current_exe()
                .ok()
                .and_then(|program| program.parent().map(Path::to_owned))
                .unwrap_or_default();
            let installed = self.install_dir.join("VasleshKon-service.exe").is_file();
            // The installed folder is not ours to write, so a winner found there is not saved.
            let data = if installed {
                self.install_dir.join("Data")
            } else {
                own.clone()
            };
            let note = own.join("VasleshKon-setup.txt");
            let discord = services.contains(&Service::Discord);
            Box::new(move |print| match Reach::real(Dns::Auto, data, note) {
                Ok(reach) => {
                    let code = diagnose::run(&reach, diagnose::setup(services), |line| print(line));
                    if discord && code.is_some() {
                        silent_media_servers().iter().all(|line| print(line));
                    }
                    code
                }
                Err(error) => {
                    print(&format!("[!] {}", vk_windows::reason(&error)));
                    Some(1)
                }
            })
        }

        fn system_check(&self) -> SystemCheck {
            Box::new(|print| match WindowsObserver::from_env() {
                Ok(observer) => health::run(&observer, print),
                Err(_) => {
                    print("[!] The Windows folders are unknown.");
                    Some(Vec::new())
                }
            })
        }

        fn about(&self) -> Vec<(&'static str, String)> {
            health::about()
        }

        fn private_names(&self) -> Vec<String> {
            health::private_names()
        }

        fn log_tail(&self) -> Vec<u8> {
            let log = self.install_dir.join("Data").join("VasleshKon.log");
            tail(&log, TAIL_BYTES as u64).unwrap_or_default()
        }

        fn discord_logs(&self) -> Vec<String> {
            let folder = |name| std::env::var_os(name).map(PathBuf::from);
            let phoenix = folder("LOCALAPPDATA").map(|local| local.join(r"Discord\phoenix\logs"));
            let legacy = folder("APPDATA").map(|roaming| roaming.join(r"discord\logs"));
            let phoenix = phoenix.iter().flat_map(|logs| {
                [
                    "discord-desktop.log",
                    "discord-desktop.log.1",
                    r"process-1\discord-desktop.log",
                ]
                .map(|name| logs.join(name))
            });
            let legacy = legacy
                .iter()
                .map(|logs| logs.join("Discord_updater_rCURRENT.log"));
            phoenix
                .chain(legacy)
                .filter_map(|path| tail(&path, DISCORD_TAIL))
                .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
                .collect()
        }

        fn clock(&self) -> Clock {
            let now = SystemTime::now().duration_since(UNIX_EPOCH);
            Clock {
                unix_seconds: now.map_or(0, |since| since.as_secs() as i64),
                offset_minutes: control::utc_offset_minutes(),
            }
        }

        fn windows_version(&self) -> String {
            control::windows_version().to_string()
        }

        fn portable(&self) -> bool {
            WindowsObserver::portable(self)
        }

        // Done here and not in the helper: an elevated program must not write into the user's folder.
        // A read-only folder only costs the choices.
        fn remember(&self, draft: &Draft) {
            if let (Some(path), Some(config)) = (self.portable_config(), helper::config_of(draft)) {
                let _ = std::fs::write(path, config.to_file_text());
            }
        }

        // The client runs unelevated, so the browser does too.
        fn open(&self, link: Link) -> io::Result<()> {
            links::open(link)
        }
    }

    /// What Discord's own voice log says about media servers that did not answer.
    fn silent_media_servers() -> Vec<String> {
        let log = std::env::var_os("APPDATA")
            .map(|roaming| Path::new(&roaming).join(r"discord\logs\discord-webrtc_0"))
            .and_then(|path| tail(&path, VOICE_TAIL))
            .unwrap_or_default();
        let mut lines = media_report(&String::from_utf8_lossy(&log));
        lines.retain(|line| line.starts_with("[!]"));
        lines
    }

    /// The last `limit` bytes. `None` when the file cannot be read.
    fn tail(path: &Path, limit: u64) -> Option<Vec<u8>> {
        let mut file = File::open(path).ok()?;
        let length = file.metadata().ok()?.len();
        file.seek(SeekFrom::Start(length.saturating_sub(limit)))
            .ok()?;
        let mut bytes = Vec::new();
        file.take(limit).read_to_end(&mut bytes).ok()?;
        Some(bytes)
    }
}
