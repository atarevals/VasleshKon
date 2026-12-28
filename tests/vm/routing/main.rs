//! Drives `dns_policy` for the VM check. It changes DNS settings, so it refuses to run outside
//! Windows Sandbox. Never shipped.

use std::io;
use std::path::Path;
use std::process::ExitCode;

use vk_core::services::Service;
use vk_windows::dns_policy::{self, System, Windows};

fn main() -> ExitCode {
    if std::env::var("USERNAME").as_deref() != Ok("WDAGUtilityAccount") {
        eprintln!("This program changes DNS settings. It runs only inside Windows Sandbox.");
        return ExitCode::from(3);
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let services = |list: &str| -> Vec<Service> {
        Service::ALL
            .into_iter()
            .filter(|service| list.contains(service.name()))
            .collect()
    };
    let system = Windows;
    let outcome = match args.as_slice() {
        ["set-rules", list] => dns_policy::set_rules(&system, &services(list))
            .and_then(|()| system.flush())
            .map(|()| "set".to_owned()),
        ["test-rules", list] => {
            Ok(dns_policy::test_rules(&system, &services(list), std::process::id()).to_string())
        }
        ["remove-rules"] => dns_policy::remove_rules(&system).map(|left| format!("{left:?}")),
        ["rules"] => system.rules().map(|rules| format!("{rules:?}")),
        // One family of one adapter; no address returns it to automatic.
        ["servers", id, family, list @ ..] => {
            let servers: Vec<_> = list.iter().filter_map(|ip| ip.parse().ok()).collect();
            system
                .set_servers(id, *family == "v6", &servers)
                .map(|()| "done".to_owned())
        }
        ["adapters"] => system.adapters().map(|adapters| format!("{adapters:?}")),
        ["cloudflare", backup] => {
            dns_policy::set_cloudflare(&system, Path::new(backup)).map(|done| format!("{done:?}"))
        }
        ["restore", backup] => dns_policy::restore(&system, Path::new(backup))
            .map(|()| "restored".to_owned())
            .map_err(|problems| io::Error::other(problems.join("; "))),
        _ => return ExitCode::from(2),
    };
    match outcome {
        Ok(line) => {
            println!("{line}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
