//! What Windows says about our programs, read the way Explorer reads it.
#![cfg(windows)]

use std::process::Command;

fn version_info(file: &str) -> String {
    let script = "[Console]::OutputEncoding = [Text.Encoding]::UTF8; \
        $v = (Get-Item -LiteralPath $env:VK_FILE).VersionInfo; \
        \"$($v.FileDescription)|$($v.ProductName)|$($v.ProductVersion)|$($v.LegalCopyright)\"";
    let out = Command::new("powershell")
        .args(["-NoProfile", "-Command", script])
        .env("VK_FILE", file)
        // A PowerShell 7 parent hands down module paths that Windows PowerShell cannot use.
        .env_remove("PSModulePath")
        .output()
        .unwrap();
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

#[test]
fn each_program_says_what_it_is() {
    for (file, description) in [
        (
            env!("CARGO_BIN_EXE_vasleshkon-service"),
            "VasleshKon setup and service",
        ),
        (env!("CARGO_BIN_EXE_vasleshkon-cli"), "VasleshKon console"),
    ] {
        let version = env!("CARGO_PKG_VERSION");
        let expected =
            format!("{description}|VasleshKon|{version}|Copyright (c) 2026 Yiğit Can İslamoğlu");
        assert_eq!(version_info(file), expected, "{file}");
    }
}
