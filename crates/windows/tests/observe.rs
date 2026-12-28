//! Compares the observer with the read-only queries the original uses, on the live machine.
//! Files are written only to Cargo's own temporary folder.
#![cfg(windows)]

use std::collections::BTreeSet;
use std::fs::{self, OpenOptions};
use std::net::TcpListener;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use vk_core::ports::Observer;
use vk_core::status::{Facts, Unreadable, evaluate};
use vk_windows::observe::WindowsObserver;
use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessHandleCount};

type Rows = BTreeSet<Vec<String>>;

/// Runs a read-only query. Each output line is one row of tab-separated fields.
fn powershell(query: &str) -> Rows {
    let script = format!(
        "$ErrorActionPreference = 'Stop'; [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
         function Row {{ $args -join \"`t\" }}
         {query}"
    );
    let output = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{query}\n{errors}");
    let text = String::from_utf8(output.stdout).unwrap();
    text.lines()
        .map(|line| line.split('\t').map(String::from).collect())
        .collect()
}

/// The machine changes while the test runs. Rows seen both before and after the query must be
/// in its answer, and its answer must not hold rows that were never seen.
fn assert_same(rows: impl Fn(&Facts) -> Rows, query: &str) {
    let observer = WindowsObserver::from_env().unwrap();
    let mut problem = String::new();
    for _ in 0..3 {
        let before = rows(&observer.observe());
        let expected = powershell(query);
        let after = rows(&observer.observe());
        let stable: Rows = before.intersection(&after).cloned().collect();
        let seen: Rows = before.union(&after).cloned().collect();
        let extra: Vec<_> = stable.difference(&expected).collect();
        let missing: Vec<_> = expected.difference(&seen).collect();
        if extra.is_empty() && missing.is_empty() {
            println!("{} rows match", stable.len());
            return;
        }
        problem = format!("only observer: {extra:?}\nonly query: {missing:?}");
    }
    panic!("{query}\n{problem}");
}

fn row<const N: usize>(fields: [String; N]) -> Vec<String> {
    fields.to_vec()
}

fn folder(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    fs::create_dir_all(folder.join("Data")).unwrap();
    folder
}

#[test]
fn listeners_match_netstat() {
    let own = [
        TcpListener::bind("127.0.0.1:0").unwrap(),
        TcpListener::bind("[::1]:0").unwrap(),
    ];
    let facts = WindowsObserver::from_env().unwrap().observe();
    for socket in &own {
        let address = socket.local_addr().unwrap();
        let listeners = facts.listeners.as_ref().unwrap();
        let found = listeners.iter().find(|l| l.address == address).unwrap();
        assert_eq!(found.pid, std::process::id());
    }
    assert_same(
        |f| {
            let listeners = f.listeners.as_ref().unwrap();
            listeners
                .iter()
                .map(|l| {
                    let port = l.address.port().to_string();
                    row([l.address.ip().to_string(), port, l.pid.to_string()])
                })
                .collect()
        },
        r"foreach ($proto in 'TCP', 'TCPv6') { foreach ($line in netstat.exe -ano -p $proto) {
            $m = [regex]::Match($line, '^\s*TCP\s+(\S+):(\d+)\s+(?:0\.0\.0\.0|\[::\]):0\s+\S.*?\s(\d+)\s*$')
            if ($m.Success) { Row ($m.Groups[1].Value.Trim('[', ']') -replace '%\d+$') $m.Groups[2].Value $m.Groups[3].Value } } }",
    );
}

#[test]
fn processes_match_get_process() {
    assert_same(
        |f| {
            let processes = f.processes.as_ref().unwrap();
            let rows = processes.iter();
            rows.map(|p| row([p.name.clone(), p.pid.to_string()]))
                .collect()
        },
        "Get-Process | Where-Object Id -ne $PID | ForEach-Object { Row $_.ProcessName $_.Id }",
    );
}

#[test]
fn powershell_command_lines_match_wmi() {
    let mut child = Command::new("powershell.exe")
        .args(["-NoProfile", "-Command", "Start-Sleep 60 # Vaslesh \u{e7}"])
        .spawn()
        .unwrap();
    let pid = child.id();
    let facts = WindowsObserver::from_env().unwrap().observe();
    let query =
        format!("Row (Get-CimInstance Win32_Process -Filter 'ProcessId={pid}').CommandLine");
    let expected = powershell(&query);
    child.kill().unwrap();
    child.wait().unwrap();
    let processes = facts.processes.unwrap();
    let process = processes.into_iter().find(|p| p.pid == pid).unwrap();
    let command_line = process.command_line.unwrap();
    assert!(command_line.contains("Vaslesh \u{e7}"), "{command_line}");
    assert_eq!(expected, Rows::from([vec![command_line]]));
}

#[test]
fn services_match_the_service_controller() {
    assert_same(
        |f| {
            let services = f.windows_services.as_ref().unwrap();
            services
                .iter()
                .map(|s| {
                    row([
                        s.name.clone(),
                        s.display_name.clone(),
                        s.running.to_string(),
                        s.disabled.to_string(),
                    ])
                })
                .collect()
        },
        "Get-Service | ForEach-Object { Row $_.Name $_.DisplayName ('' + ($_.Status -eq 'Running')).ToLower() ('' + ($_.StartType -eq 'Disabled')).ToLower() }",
    );
}

#[test]
fn service_pids_match_wmi() {
    assert_same(
        |f| {
            let services = f.windows_services.as_ref().unwrap();
            let running = services.iter().filter(|s| s.pid > 0);
            running
                .map(|s| row([s.name.clone(), s.pid.to_string()]))
                .collect()
        },
        "Get-CimInstance Win32_Service -Filter 'ProcessId>0' | ForEach-Object { Row $_.Name $_.ProcessId }",
    );
}

#[test]
fn drivers_match_the_service_controller() {
    assert_same(
        |f| {
            let drivers = f.running_drivers.as_ref().unwrap();
            drivers.iter().map(|name| row([name.clone()])).collect()
        },
        "Add-Type -AssemblyName System.ServiceProcess
         [ServiceProcess.ServiceController]::GetDevices() | Where-Object { $_.Status -eq 'Running' } | ForEach-Object { Row $_.ServiceName }",
    );
}

/// The proxy service may not be installed here, so other services stand in for it.
#[test]
fn a_named_service_matches_wmi() {
    for name in [
        "Dnscache",
        "LanmanServer",
        "Dhcp",
        "TrustedInstaller",
        "VasleshKonProxy",
    ] {
        let mut observer = WindowsObserver::from_env().unwrap();
        observer.service_name = name.into();
        let service = observer.observe().service.unwrap();
        let rows: Rows = service
            .iter()
            .map(|s| {
                row([
                    s.path.clone(),
                    s.account.clone(),
                    s.auto_start.to_string(),
                    s.running.to_string(),
                    s.pid.to_string(),
                ])
            })
            .collect();
        let expected = powershell(&format!(
            "Get-CimInstance Win32_Service -Filter \"Name='{name}'\" | ForEach-Object {{
             Row $_.PathName $_.StartName ('' + ($_.StartMode -eq 'Auto')).ToLower() ('' + ($_.State -eq 'Running')).ToLower() $_.ProcessId }}"
        ));
        assert_eq!(rows, expected, "{name}");
        println!("{name}: {rows:?}");
    }
}

#[test]
fn adapters_match_get_net_adapter() {
    let up = |f: &Facts| -> Rows {
        let adapters = f.adapters.as_ref().unwrap();
        let up = adapters.iter().filter(|a| a.up);
        up.map(|a| {
            let dns: Vec<String> = a.ipv4_dns.iter().map(|ip| ip.to_string()).collect();
            let hardware = a.hardware.to_string();
            row([
                a.name.clone(),
                a.description.clone(),
                hardware,
                dns.join(","),
            ])
        })
        .collect()
    };
    // An adapter that TCP/IP is not bound to, such as the second one of an Azure VM, does not count.
    let expected = powershell(
        "$ip = (Get-NetIPInterface).ifIndex
         Get-NetAdapter | Where-Object { $_.Status -eq 'Up' -and $_.ifIndex -in $ip } | ForEach-Object {
         $dns = (Get-DnsClientServerAddress -InterfaceIndex $_.ifIndex -AddressFamily IPv4).ServerAddresses -join ','
         Row $_.Name $_.InterfaceDescription ('' + $_.HardwareInterface).ToLower() $dns }",
    );
    let rows = up(&WindowsObserver::from_env().unwrap().observe());
    println!("{rows:?}");
    // Get-NetAdapter hides loopback and other software interfaces, which core ignores by name.
    let missing: Vec<_> = expected.difference(&rows).collect();
    assert!(missing.is_empty(), "{missing:?}\n{rows:?}");
    for extra in rows.difference(&expected) {
        assert_eq!(extra[2], "false", "hidden hardware adapter: {extra:?}");
    }
}

#[test]
fn dns_rules_match_the_cmdlet() {
    assert_same(
        |f| {
            let rules = f.dns_rules.as_ref().unwrap();
            let rows = rules.iter();
            rows.map(|r| row([r.comment.clone(), r.display_name.clone()]))
                .collect()
        },
        "Get-DnsClientNrptRule | ForEach-Object { Row $_.Comment $_.DisplayName }",
    );
}

#[test]
fn hosts_text_is_complete() {
    let facts = WindowsObserver::from_env().unwrap().observe();
    let root = std::env::var("SystemRoot").unwrap();
    let bytes = fs::read(format!(r"{root}\System32\drivers\etc\hosts")).unwrap();
    assert!(!bytes.is_empty());
    let hosts = facts.hosts.unwrap();
    assert_eq!(
        hosts.lines().count(),
        bytes
            .split(|&b| b == b'\n')
            .filter(|l| !l.is_empty())
            .count()
    );
}

/// Readable tasks must match the cmdlet. Unreadable ones must say so instead of looking absent.
#[test]
fn scheduled_tasks_match_the_cmdlet() {
    let tasks = powershell(
        r"Get-ScheduledTask -TaskPath '\' | Where-Object { $_.Actions[0].Execute } | ForEach-Object { Row $_.TaskName $_.Actions[0].Arguments }",
    );
    let (mut readable, mut denied) = (0, 0);
    for task in &tasks {
        let mut observer = WindowsObserver::from_env().unwrap();
        observer.legacy_task_name = task[0].clone();
        match observer.observe().legacy_task {
            Ok(arguments) => {
                assert_eq!(arguments.as_ref(), Some(&task[1]), "{}", task[0]);
                readable += 1;
            }
            Err(Unreadable) => denied += 1,
        }
    }
    println!("{readable} readable, {denied} denied");
    let mut observer = WindowsObserver::from_env().unwrap();
    observer.legacy_task_name = "VasleshKon missing".into();
    assert_eq!(observer.observe().legacy_task, Ok(None));
}

#[test]
fn install_files_are_missing_present_or_unreadable() {
    let mut observer = WindowsObserver::from_env().unwrap();
    observer.install_dir = folder("install");
    let exe = observer.install_dir.join("VasleshKon-service.exe");
    let config = observer.install_dir.join("service.conf");
    let learned = observer.install_dir.join(r"Data\VasleshKon-strategy.txt");
    let _ = fs::remove_file(&exe);
    let _ = fs::remove_file(&config);
    fs::write(&learned, "v9:split2").unwrap();

    let facts = observer.observe();
    assert_eq!(facts.expected_exe, exe.to_str().unwrap());
    assert_eq!(facts.exe_present, Ok(false));
    assert_eq!(facts.config, Ok(None));
    assert_eq!(facts.learned_method, Ok(None));

    fs::write(&exe, "").unwrap();
    fs::write(&config, "mode=auto\r\n").unwrap();
    let facts = observer.observe();
    assert_eq!(facts.exe_present, Ok(true));
    assert_eq!(facts.config, Ok(Some("mode=auto\r\n".into())));
    assert_eq!(facts.learned_method, Ok(Some("v9:split2".into())));

    // An exclusive handle fails the read the way a denied file does, without changing permissions.
    let lock = OpenOptions::new().read(true).share_mode(0).open(&config);
    let facts = observer.observe();
    assert_eq!(facts.config, Err(Unreadable));
    assert!(evaluate(&facts).unknown_facts.contains(&"config"));
    drop(lock);
}

fn handle_count() -> u32 {
    let mut count = 0;
    // SAFETY: the pseudo handle is always valid and `count` receives the result.
    let ok = unsafe { GetProcessHandleCount(GetCurrentProcess(), &mut count) };
    assert_ne!(ok, 0);
    count
}

/// Other tests open handles in the same process, so this one runs alone:
/// `cargo test -p vk-windows --test observe -- --ignored --nocapture`
#[test]
#[ignore = "needs a process of its own"]
fn a_thousand_observations_are_fast_and_leak_nothing() {
    let observer = WindowsObserver::from_env().unwrap();
    let start = Instant::now();
    println!("unread: {:?}", evaluate(&observer.observe()).unknown_facts);
    println!("first: {:?}", start.elapsed());
    for _ in 0..20 {
        observer.observe();
    }
    let before = handle_count();
    let mut times: Vec<_> = (0..1000)
        .map(|_| {
            let start = Instant::now();
            observer.observe();
            start.elapsed()
        })
        .collect();
    let after = handle_count();
    times.sort();
    println!(
        "median {:?}, p99 {:?}, max {:?}",
        times[500], times[989], times[999]
    );
    println!("handles {before} -> {after}");
    // Windows' RPC client adds and removes a few handles every 30 seconds, even while idle.
    // One leaked handle per observation would add 1000.
    assert!(after < before + 10, "{before} -> {after}");
    assert!(times[989].as_millis() < 300, "{:?}", times[989]);
}
