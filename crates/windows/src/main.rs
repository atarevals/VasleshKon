//! The Windows host. Each role is exclusive and chosen by the arguments, which are the
//! original service program's. Without any, Windows is starting the service. Like the original it
//! has no console, so output is seen only through a pipe. Commands for people are in `cli.rs`.
#![windows_subsystem = "windows"]

use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use tokio::runtime::Builder;
use tokio::sync::watch;
use vk_core::config::{Dns, ServiceConfig};
use vk_core::services::Service;
use vk_windows::backend::{Engine, Network, record};
use vk_windows::diagnose::{self, Reach};
use vk_windows::service;

const SERVICE: &str = "VasleshKonProxy";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args.as_slice() {
        [] => run_service().map_err(|error| error.to_string()),
        ["--check-config", path] => {
            return match read_config(Path::new(path)) {
                Ok(_) => ExitCode::SUCCESS,
                Err(_) => ExitCode::from(2),
            };
        }
        // The original's arguments: the services, then the log beside the saved method.
        ["--diagnose", services, log] => return test_connection(services, Path::new(log)),
        ["--update-tls"] => return compare_update_tls(),
        // The window's elevated helper. It checks its own arguments.
        ["--setup", rest @ ..] => {
            return vk_windows::helper::run(rest).unwrap_or_else(|error| {
                eprintln!("[!] {}", vk_windows::reason(&error));
                ExitCode::FAILURE
            });
        }
        ["--tray"] => show_tray(false),
        ["--app-tray"] => show_tray(true),
        _ => return ExitCode::from(2),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("[!] {message}");
            ExitCode::FAILURE
        }
    }
}

/// The icon of the signed-in user, working from the folder of this program.
fn show_tray(app_folder: bool) -> Result<(), String> {
    let program = std::env::current_exe().map_err(|error| vk_windows::reason(&error))?;
    let folder = program.parent().ok_or("the program has no folder")?;
    vk_windows::tray::run(folder, app_folder).map_err(|error| vk_windows::reason(&error))
}

/// The services named anywhere in the argument, matching case. None means the defaults.
fn requested(services: &str) -> Vec<Service> {
    Service::ALL
        .into_iter()
        .filter(|service| services.contains(service.name()))
        .collect()
}

/// The folder of a log path, which also holds the saved method.
fn folder_of(log: &Path) -> &Path {
    log.parent()
        .filter(|folder| !folder.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

/// One line of UTF-8 on standard output. `false` when nothing reads it any more.
fn say(line: &str) -> bool {
    let mut output = io::stdout().lock();
    write!(output, "{line}\r\n")
        .and_then(|()| output.flush())
        .is_ok()
}

fn reach(folder: &Path) -> Result<Reach, ExitCode> {
    let note = folder.join("VasleshKon-setup.txt");
    Reach::real(Dns::Auto, folder.to_owned(), note).map_err(|error| {
        eprintln!("[!] {error}");
        ExitCode::FAILURE
    })
}

/// Exits with 0 when every service passed and 6 when one did not.
fn test_connection(services: &str, log: &Path) -> ExitCode {
    let reach = match reach(folder_of(log)) {
        Ok(reach) => reach,
        Err(code) => return code,
    };
    let mut setup = diagnose::setup(requested(services));
    setup.script_checks = false;
    diagnose::run(&reach, setup, say).map_or(ExitCode::FAILURE, ExitCode::from)
}

fn compare_update_tls() -> ExitCode {
    let reach = match reach(Path::new(".")) {
        Ok(reach) => reach,
        Err(code) => return code,
    };
    for row in diagnose::update_tls(&reach) {
        say(&row);
    }
    ExitCode::SUCCESS
}

fn read_config(path: &Path) -> io::Result<ServiceConfig> {
    let bytes = fs::read(path)
        .map_err(|e| io::Error::new(e.kind(), format!("Could not read service.conf: {e}")))?;
    ServiceConfig::parse_bytes(&bytes).map_err(io::Error::other)
}

/// Works in the folder of this program. A service has no console, so problems go to the log.
fn run_service() -> io::Result<()> {
    let program = std::env::current_exe()?;
    let folder = program.parent().ok_or(io::ErrorKind::NotFound)?.to_owned();
    let data = folder.join("Data");
    let panics = data.clone();
    std::panic::set_hook(Box::new(move |panic| record(&panics, &panic.to_string())));
    service::run(SERVICE, move |running| {
        let stop = running.stop.clone();
        serve(&folder, Network::real, stop, || running.ready())
            .inspect_err(|error| record(&data, &vk_windows::reason(error)))
    })
}

/// Runs the engine until `stop` turns true or it breaks down. `ready` is called in between.
fn serve(
    folder: &Path,
    network: impl FnOnce() -> io::Result<Network>,
    mut stop: watch::Receiver<bool>,
    ready: impl FnOnce(),
) -> io::Result<()> {
    let config = read_config(&folder.join("service.conf"))?;
    let runtime = Builder::new_current_thread().enable_all().build()?;
    let engine = Engine::start(&config, &folder.join("Data"), network()?)?;
    ready();
    runtime.block_on(async {
        tokio::select! {
            // A stop wins over a failure at the same moment, or Windows would restart.
            biased;
            _ = stop.wait_for(|stop| *stop) => Ok(()),
            error = engine.failed() => Err(error),
        }
    })
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::net::{Ipv4Addr, SocketAddrV4, TcpListener};
    use std::path::PathBuf;

    use vk_windows::tls::TlsClient;

    use super::*;

    const CONFIG: &str =
        "mode=splitsni\r\nservices=Discord\r\ndns=auto\r\nbridge=off\r\ntray=on\r\nlog=normal\r\n";

    /// Next to the test program, because the system folder may be on another drive.
    fn folder(name: &str, config: Option<&str>) -> PathBuf {
        let program = std::env::current_exe().unwrap();
        let folder = program.with_file_name(format!("service-{name}"));
        fs::create_dir_all(folder.join("Data")).unwrap();
        let _ = fs::remove_file(folder.join("Data").join("VasleshKon.log"));
        let _ = fs::remove_file(folder.join("service.conf"));
        if let Some(config) = config {
            fs::write(folder.join("service.conf"), config).unwrap();
        }
        folder
    }

    /// Answers no lookup, so nothing leaves this machine.
    fn local(proxy_port: u16) -> io::Result<Network> {
        Ok(Network {
            tls: TlsClient::new()?,
            lookup: Box::new(|_, _| None),
            proxy_port,
            dns: SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0),
            bridge_port: 0,
            server_port: 1,
            voice_ports: &[],
        })
    }

    /// The result and whether `ready` was called.
    fn run(folder: &Path, network: impl FnOnce() -> io::Result<Network>) -> (io::Result<()>, bool) {
        let ready = Cell::new(false);
        // Already stopped, so that a working service returns as soon as it is ready.
        let (_stop, stopped) = watch::channel(true);
        let result = serve(folder, network, stopped, || ready.set(true));
        (result, ready.get())
    }

    #[test]
    fn a_working_service_is_ready_and_then_stops() {
        let (result, ready) = run(&folder("good", Some(CONFIG)), || local(0));
        result.unwrap();
        assert!(ready);
    }

    #[test]
    fn every_failed_start_happens_before_ready_and_says_why() {
        let taken = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = taken.local_addr().unwrap().port();
        let fails = |name, config, network: fn(u16) -> io::Result<Network>| {
            let (result, ready) = run(&folder(name, config), || network(port));
            assert!(!ready, "{name}");
            result.unwrap_err().to_string()
        };
        let missing = fails("missing", None, local);
        assert!(
            missing.starts_with("Could not read service.conf: "),
            "{missing}"
        );
        let unknown = fails("bad", Some("colour=red\r\n"), local);
        assert_eq!(unknown, "Unknown setting: \"colour\".");
        let network = |_| Err(io::Error::other("no certificates"));
        assert_eq!(fails("network", Some(CONFIG), network), "no certificates");
        assert!(!fails("busy", Some(CONFIG), local).is_empty());
    }

    #[test]
    fn the_test_arguments_read_as_in_the_original() {
        assert_eq!(
            requested("Wattpad,Discord"),
            [Service::Discord, Service::Wattpad]
        );
        assert_eq!(requested("discord"), []);
        assert_eq!(
            folder_of(Path::new(r"C:\x\Data\VasleshKon.log")),
            Path::new(r"C:\x\Data")
        );
        assert_eq!(folder_of(Path::new("VasleshKon.log")), Path::new("."));
    }

    #[test]
    fn a_problem_becomes_one_line_in_the_log() {
        let folder = folder("record", None);
        record(&folder.join("Data"), "panicked at main.rs:1:\nbroken");
        let log = fs::read_to_string(folder.join("Data").join("VasleshKon.log")).unwrap();
        assert_eq!(log[9..], *"[!] Service · panicked at main.rs:1: broken\r\n");
    }
}
