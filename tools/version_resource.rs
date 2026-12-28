// Shared by the build scripts of vk-windows and vk-client, which `include!` it. Compiles the
// version information and icon of one program with rc.exe (MSVC) or windres (GNU), so that
// Windows can name it, without a build dependency.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

/// Returns the compiled resource to hand to the linker. `file_name` is what ships.
fn version_resource(description: &str, file_name: &str, library: bool) -> PathBuf {
    let variable = |name: &str| env::var(name).unwrap_or_else(|_| panic!("{name} is not set"));
    let root = PathBuf::from(variable("CARGO_MANIFEST_DIR")).join("../..");
    let runner = root.join("app/windows/runner");
    let icon = runner.join("resources/app_icon.ico");
    let script = runner.join("Runner.rc");
    for input in [&icon, &script, &root.join("tools/version_resource.rs")] {
        println!("cargo:rerun-if-changed={}", input.display());
    }

    // One copyright line for every program, the one the app already carries.
    let runner_rc = fs::read_to_string(&script).expect("Runner.rc cannot be read");
    let copyright = runner_rc
        .lines()
        .find_map(|line| {
            line.split_once(r#"VALUE "LegalCopyright", ""#)?
                .1
                .split_once('"')
        })
        .expect("Runner.rc has no LegalCopyright")
        .0;

    let numbers = ["MAJOR", "MINOR", "PATCH"]
        .map(|part| variable(&format!("CARGO_PKG_VERSION_{part}")))
        .join(",");
    let version = variable("CARGO_PKG_VERSION");
    let icon = icon.display().to_string().replace('\\', "/");
    // 1 is an application, 2 a library.
    let kind = if library { 2 } else { 1 };
    let text = format!(
        r#"#pragma code_page(65001)
1 ICON "{icon}"
1 VERSIONINFO
FILEVERSION {numbers},0
PRODUCTVERSION {numbers},0
FILEOS 0x40004
FILETYPE {kind}
{{
  BLOCK "StringFileInfo"
  {{
    BLOCK "040904b0"
    {{
      VALUE "FileDescription", "{description}"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "{file_name}"
      VALUE "LegalCopyright", "{copyright}"
      VALUE "OriginalFilename", "{file_name}"
      VALUE "ProductName", "VasleshKon"
      VALUE "ProductVersion", "{version}"
    }}
  }}
  BLOCK "VarFileInfo"
  {{
    VALUE "Translation", 0x409, 1200
  }}
}}
"#
    );
    let out = PathBuf::from(variable("OUT_DIR"));
    let source = out.join(format!("{file_name}.rc"));
    fs::write(&source, text).expect("the resource script cannot be written");
    compile(&source, variable("CARGO_CFG_TARGET_ENV") == "msvc")
}

fn compile(source: &Path, msvc: bool) -> PathBuf {
    let (variable, mut command, compiled) = if msvc {
        let compiled = source.with_extension("res");
        println!("cargo:rerun-if-env-changed=RC");
        let program = env::var_os("RC").map_or_else(sdk_rc, PathBuf::from);
        let mut command = Command::new(program);
        command.arg("/nologo").arg("/fo").arg(&compiled).arg(source);
        ("RC", command, compiled)
    } else {
        let compiled = source.with_extension("o");
        println!("cargo:rerun-if-env-changed=WINDRES");
        let mut command = Command::new(env::var_os("WINDRES").unwrap_or("windres".into()));
        command.args(["--use-temp-file", "-c", "65001", "-O", "coff"]);
        command.arg("-i").arg(source).arg("-o").arg(&compiled);
        ("WINDRES", command, compiled)
    };
    let status = command.status().unwrap_or_else(|error| {
        panic!(
            "No resource compiler: {:?} did not start ({error}). Install the Windows SDK \
             (rc.exe) or put w64devkit's windres on PATH, or set {variable}.",
            command.get_program()
        )
    });
    assert!(status.success(), "{:?} failed", command.get_program());
    compiled
}

/// rc.exe of the newest installed Windows SDK, or whatever PATH holds.
fn sdk_rc() -> PathBuf {
    let kits = env::var_os("ProgramFiles(x86)")
        .map(|folder| PathBuf::from(folder).join(r"Windows Kits\10\bin"));
    let numbers = |path: &Path| -> Vec<u32> {
        let name = path.file_name().and_then(|name| name.to_str());
        let parts = name.unwrap_or_default().split('.');
        parts.filter_map(|part| part.parse().ok()).collect()
    };
    kits.and_then(|kits| fs::read_dir(kits).ok())
        .into_iter()
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|version| version.join(r"x64\rc.exe").is_file())
        .max_by_key(|version| numbers(version))
        .map_or_else(|| "rc.exe".into(), |version| version.join(r"x64\rc.exe"))
}
