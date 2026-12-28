//! The copy of the whole package in the `App` folder, so that the folder of the ZIP can be deleted.
//!
//! `MANIFEST.sha256` in the package lists every other file in the format of `sha256sum`, with paths below
//! that folder. It finds a damaged download. It proves nothing about who made the package.

use std::collections::BTreeSet;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use windows_sys::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};

use crate::setup::{random, read, remove_file, replace, staged, write_file};

pub const MANIFEST: &str = "MANIFEST.sha256";

struct Entry {
    hash: String,
    path: String,
}

/// `None` unless every line is a hash and a plain path that stays inside the folder.
fn parse(text: &[u8]) -> Option<Vec<Entry>> {
    let entries: Option<Vec<_>> = std::str::from_utf8(text)
        .ok()?
        .lines()
        .map(|line| {
            let (hash, path) = line.split_once("  ")?;
            let is_hash = hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit());
            (is_hash && path.split('/').all(is_plain)).then(|| Entry {
                hash: hash.to_ascii_lowercase(),
                path: path.to_owned(),
            })
        })
        .collect();
    entries.filter(|entries| !entries.is_empty())
}

fn is_plain(name: &str) -> bool {
    // This also covers "." and "..". Windows drops a dot or a space at the end.
    !name.is_empty()
        && !name.ends_with(['.', ' '])
        && !name.contains(|c: char| c.is_control() || r#"\:*?"<>|"#.contains(c))
}

pub(crate) fn sha256(bytes: &[u8]) -> io::Result<String> {
    let mut hash = [0; 32];
    let length = u32::try_from(bytes.len()).map_err(io::Error::other)?;
    // SAFETY: both buffers are valid for the lengths given, and no secret is used.
    let status = unsafe {
        BCryptHash(
            BCRYPT_SHA256_ALG_HANDLE,
            std::ptr::null(),
            0,
            bytes.as_ptr(),
            length,
            hash.as_mut_ptr(),
            hash.len() as u32,
        )
    };
    if status != 0 {
        return Err(io::Error::other("SHA-256 is not available."));
    }
    Ok(hash.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// Everything an earlier setup put into `app`, also one that did not get to its end.
fn installed(app: &Path) -> io::Result<Vec<String>> {
    let manifest = app.join(MANIFEST);
    let mut paths = Vec::new();
    for list in [staged(&manifest), manifest] {
        let entries = read(&list)?.and_then(|text| parse(&text));
        paths.extend(entries.into_iter().flatten().map(|entry| entry.path));
    }
    Ok(paths)
}

/// Copies the package in `from` to `app`, which has to exist. Files that are already right are not
/// touched, so this also works from `app` itself while its programs run.
pub fn install(from: &Path, app: &Path) -> io::Result<()> {
    let text = read(&from.join(MANIFEST))?
        .ok_or_else(|| io::Error::other("The list of files is missing. Extract the ZIP again."))?;
    let entries = parse(&text)
        .ok_or_else(|| io::Error::other("The list of files is damaged. Extract the ZIP again."))?;
    let earlier = installed(app)?;
    let manifest = app.join(MANIFEST);
    write_file(&staged(&manifest), &text)?;

    // Nothing is replaced until every file is there and intact.
    let mut waiting = Vec::new();
    for Entry { hash, path } in &entries {
        let target = app.join(path);
        if let Some(bytes) = read(&target)?
            && sha256(&bytes)? == *hash
        {
            continue;
        }
        let bytes = read(&from.join(path))?.unwrap_or_default();
        if sha256(&bytes)? != *hash {
            return Err(io::Error::other(format!(
                "{path} is missing or damaged. Extract the ZIP again."
            )));
        }
        fs::create_dir_all(target.parent().ok_or(ErrorKind::InvalidInput)?)?;
        write_file(&staged(&target), &bytes)?;
        waiting.push(target);
    }
    for target in waiting {
        replace(&staged(&target), &target).map_err(|e| named(&target, &e))?;
    }
    for path in earlier {
        if !entries.iter().any(|e| e.path.eq_ignore_ascii_case(&path)) {
            let path = app.join(path);
            remove_file(&path).map_err(|e| named(&path, &e))?;
            // Fails, as it should, at the first folder that is still used.
            let mut parents = path.ancestors().skip(1).take_while(|p| *p != app);
            let _ = parents.try_for_each(fs::remove_dir);
        }
    }
    // Last, so that until then the next setup still knows the earlier files.
    replace(&staged(&manifest), &manifest)
}

fn named(path: &Path, error: &io::Error) -> io::Error {
    let text = format!("{}: {}", path.display(), crate::reason(error));
    io::Error::new(error.kind(), text)
}

/// Deletes the listed files and every folder that is empty then. A file in use is handed to
/// `at_restart`. Returns whether there was one.
pub fn remove(app: &Path, at_restart: &dyn Fn(&Path) -> io::Result<()>) -> io::Result<bool> {
    let mut in_use = false;
    let mut folders = BTreeSet::from([app.to_owned()]);
    for path in installed(app)? {
        let path = app.join(path);
        remove_file(&staged(&path))?;
        in_use |= remove_or_set_aside(&path, at_restart).map_err(|e| named(&path, &e))?;
        let parents = path.ancestors().skip(1).take_while(|p| *p != app);
        folders.extend(parents.map(Path::to_owned));
    }
    remove_file(&staged(&app.join(MANIFEST)))?;
    remove_file(&app.join(MANIFEST))?;
    // A folder sorts before what is in it.
    for folder in folders.iter().rev() {
        if fs::remove_dir(folder).is_err() && in_use {
            // Windows only deletes it if it is empty by then.
            let _ = at_restart(folder);
        }
    }
    Ok(in_use)
}

/// A program that runs cannot be deleted, but renamed. Without the new name, Windows would delete
/// a copy that was installed again before the restart.
fn remove_or_set_aside(
    path: &Path,
    at_restart: &dyn Fn(&Path) -> io::Result<()>,
) -> io::Result<bool> {
    let Err(error) = remove_file(path) else {
        return Ok(false);
    };
    let mut aside = path.as_os_str().to_owned();
    aside.push(format!(".{:016x}.old", random()));
    let aside = PathBuf::from(aside);
    if fs::rename(path, &aside).is_err() {
        return Err(error);
    }
    if let Err(error) = at_restart(&aside) {
        // The list only knows the old name.
        let _ = fs::rename(&aside, path);
        return Err(error);
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::process::{Command, Stdio};

    use super::*;

    /// An empty folder beside the test program.
    fn folder(name: &str) -> PathBuf {
        let program = std::env::current_exe().unwrap();
        let folder = program.with_file_name(format!("package-{name}"));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(folder.join("app")).unwrap();
        folder
    }

    fn package(folder: &Path, files: &[(&str, &[u8])]) -> PathBuf {
        let mut list = String::new();
        for (path, bytes) in files {
            let file = folder.join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(&file, bytes).unwrap();
            list += &format!("{}  {path}\n", sha256(bytes).unwrap());
        }
        fs::write(folder.join(MANIFEST), list).unwrap();
        folder.to_owned()
    }

    fn never(path: &Path) -> io::Result<()> {
        panic!("{} is not in use", path.display())
    }

    #[test]
    fn the_hash_is_sha256() {
        let empty = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
        assert_eq!(sha256(b"").unwrap(), empty);
    }

    #[test]
    fn a_path_cannot_leave_the_folder() {
        let hash = "a".repeat(64);
        let accepts = |path: &str| parse(format!("{hash}  {path}\n").as_bytes()).is_some();
        assert!(accepts("data/flutter_assets/a b.txt"));
        for wrong in [
            "",
            "../x",
            "data/../../x",
            "/x",
            "C:/x",
            r"data\x",
            "x:stream",
            "x.",
            "a//b",
        ] {
            assert!(!accepts(wrong), "{wrong}");
        }
        assert!(parse(b"").is_none());
        assert!(parse(b"abc  x\n").is_none());
        // One wrong line spoils the list.
        assert!(parse(format!("{hash}  x\nnonsense\n").as_bytes()).is_none());
    }

    #[test]
    fn an_upgrade_replaces_adds_and_deletes_only_its_own_files() {
        let root = folder("upgrade");
        let app = root.join("app");
        let old = package(
            &root.join("old"),
            &[("vk.exe", b"1"), ("gone/old.dll", b"1"), ("Case.dll", b"1")],
        );
        install(&old, &app).unwrap();
        fs::write(app.join("notes.txt"), "mine").unwrap();

        let new = package(
            &root.join("new"),
            &[("vk.exe", b"2"), ("data/new.so", b"2"), ("case.dll", b"1")],
        );
        // Again, and then from the installed copy, changes nothing more.
        for from in [&new, &new, &app] {
            install(from, &app).unwrap();
            assert_eq!(fs::read(app.join("vk.exe")).unwrap(), b"2");
            assert_eq!(fs::read(app.join("data/new.so")).unwrap(), b"2");
            assert!(app.join("case.dll").exists());
            assert!(!app.join("gone/old.dll").exists());
            assert!(!staged(&app.join("vk.exe")).exists());
        }

        assert!(!remove(&app, &never).unwrap());
        let left: Vec<_> = fs::read_dir(&app).unwrap().flatten().collect();
        let names: Vec<_> = left.iter().map(|entry| entry.file_name()).collect();
        assert_eq!(names, ["notes.txt"]);
        // Repeating a step that was interrupted is harmless.
        assert!(!remove(&app, &never).unwrap());
    }

    #[test]
    fn a_damaged_package_changes_no_file() {
        let root = folder("damaged");
        let app = root.join("app");
        install(&package(&root.join("old"), &[("a.dll", b"1")]), &app).unwrap();
        let new = package(&root.join("new"), &[("a.dll", b"2"), ("b.dll", b"2")]);
        for break_it in [
            |new: &Path| fs::write(new.join("b.dll"), "x").unwrap(),
            |new: &Path| fs::remove_file(new.join("b.dll")).unwrap(),
            |new: &Path| fs::remove_file(new.join(MANIFEST)).unwrap(),
        ] {
            break_it(&new);
            assert!(install(&new, &app).is_err());
            assert_eq!(fs::read(app.join("a.dll")).unwrap(), b"1");
        }
        // The files of the failed attempt are known, too.
        assert!(!remove(&app, &never).unwrap());
        assert!(!app.exists());
    }

    /// `VK_PACKAGE` is a folder made by `tools/package.ps1`. It is only read.
    #[test]
    #[ignore = "needs a built package in VK_PACKAGE"]
    fn a_real_package_is_installed_repaired_and_removed() {
        let from = PathBuf::from(std::env::var_os("VK_PACKAGE").unwrap());
        let app = folder("real").join("app");
        install(&from, &app).unwrap();
        for program in [
            "vasleshkon.exe",
            "vasleshkon-cli.exe",
            "VasleshKon-service.exe",
        ] {
            assert!(app.join(program).is_file(), "{program}");
        }
        fs::write(app.join("vk_client.dll"), "damaged").unwrap();
        assert!(install(&app, &app).is_err());
        install(&from, &app).unwrap();
        install(&app, &app).unwrap();
        // Nothing may be left that the list does not name.
        assert!(!remove(&app, &never).unwrap());
        assert!(!app.exists());
    }

    /// Nothing here is marked for the restart. That would change this computer.
    #[test]
    fn a_running_program_is_set_aside_under_another_name() {
        let root = folder("running");
        let app = root.join("app");
        let system = std::env::var("SystemRoot").unwrap();
        let program = fs::read(Path::new(&system).join(r"System32\PING.EXE")).unwrap();
        let new = package(&root.join("new"), &[("bin/run.exe", &program)]);
        install(&new, &app).unwrap();
        let mut running = Command::new(app.join("bin/run.exe"))
            .args(["-n", "30", "127.0.0.1"])
            .stdout(Stdio::null())
            .spawn()
            .unwrap();

        // Without a mark it keeps its name, so that the next attempt finds it.
        assert!(remove(&app, &|_| Err(ErrorKind::PermissionDenied.into())).is_err());
        assert!(app.join("bin/run.exe").exists());

        let marked = RefCell::new(Vec::new());
        let mark = |path: &Path| {
            marked.borrow_mut().push(path.to_owned());
            Ok(())
        };
        let in_use = remove(&app, &mark);
        // The same package again, before the restart.
        fs::create_dir_all(&app).unwrap();
        let again = install(&new, &app);
        running.kill().unwrap();
        running.wait().unwrap();

        assert!(in_use.unwrap());
        again.unwrap();
        let marked = marked.into_inner();
        assert_eq!(marked[1..], [app.join("bin"), app.clone()]);
        assert!(marked[0].extension().is_some_and(|e| e == "old") && marked[0].exists());
        assert!(!marked.contains(&app.join("bin/run.exe")));
        assert!(app.join("bin/run.exe").exists());
    }
}
