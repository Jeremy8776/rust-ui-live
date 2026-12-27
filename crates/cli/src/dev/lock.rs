//! Ownership of a run directory by one runner at a time.
//!
//! The lock records the runner's PID and start time. A lock whose process no longer runs is
//! stale and is replaced, so a killed runner cannot block the default run directory. A live
//! runner or a live app's session is never taken over.
use super::owned;
use rust_ui_live_core::SessionInfo;
use std::{
    env::consts::EXE_SUFFIX,
    fs::{self, OpenOptions},
    io::{ErrorKind, Write},
    path::Path,
};

/// Claims `run_dir` and returns the lock bytes, which the owner compares before removal.
pub fn acquire(run_dir: &Path) -> Result<Vec<u8>, String> {
    let lock = owned::Identity::get(std::process::id())
        .ok_or("Cannot identify this runner process")?
        .stamp()
        .into_bytes();
    let path = run_dir.join("runner.lock");
    claim(&path, &lock)?;
    // The lock is ours from here; release it if the directory still cannot be used.
    if let Err(error) = clear_leftovers(run_dir) {
        let _ = fs::remove_file(path);
        return Err(error);
    }
    Ok(lock)
}

/// Creates the runner lock. A lock whose owner no longer runs (killed runner, closed
/// terminal, power loss) is replaced, so the default run directory stays usable.
fn claim(path: &Path, lock: &[u8]) -> Result<(), String> {
    for _ in 0..2 {
        match OpenOptions::new().write(true).create_new(true).open(path) {
            Ok(mut file) => return file.write_all(lock).map_err(|e| e.to_string()),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {
                let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
                match owned::stamp_owner_alive(&text) {
                    Some(false) => {
                        println!("Replacing the lock of a runner that is no longer running.");
                        fs::remove_file(path).map_err(|e| e.to_string())?;
                    }
                    Some(true) => {
                        return Err("Run directory is owned by a running runner; stop it or use another --run-dir".into());
                    }
                    None => {
                        return Err(format!(
                            "Unreadable runner lock; check and delete {}",
                            path.display()
                        ));
                    }
                }
            }
            Err(error) => return Err(format!("Run directory is inaccessible: {error}")),
        }
    }
    Err("Another runner claimed the run directory first".into())
}

/// With the lock held, removes what an earlier runner left behind: its stop request, the
/// manifest of an app that has exited, its copied executables and its hot-patch files. A live
/// app is never taken over.
fn clear_leftovers(run_dir: &Path) -> Result<(), String> {
    let session = run_dir.join("session.json");
    if session.exists() {
        let info: SessionInfo =
            serde_json::from_slice(&fs::read(&session).map_err(|e| e.to_string())?)
                .map_err(|e| format!("Unreadable session manifest in the run directory: {e}"))?;
        // Read after the contents: a manifest replaced in between then looks newer, not older.
        let written = fs::metadata(&session).and_then(|m| m.modified()).ok();
        // A process that started after the manifest was written has only inherited the PID of
        // an app that crashed. If either time is unknown, assume that it is the app.
        let owner = owned::Identity::get(info.pid)
            .filter(|process| written.is_none_or(|time| !process.started_after(time)));
        if owner.is_some() {
            return Err(format!(
                "Run directory has a session whose process {} may still be running; close that app or use another --run-dir",
                info.pid
            ));
        }
        fs::remove_file(&session).map_err(|e| e.to_string())?;
    }
    remove_if_present(&run_dir.join("stop"))?;
    clear_executables(run_dir);
    // Only hot-patching needs these gone, and it checks again. Do not block a plain run.
    if let Err(error) = clear_patch_files(run_dir) {
        println!("Could not clear an earlier hot-patch session: {error}");
    }
    Ok(())
}

/// Removes the executables that earlier runs copied here, tens of megabytes each. Only regular
/// files directly in the run directory; `file_type` does not follow links. One that cannot be
/// removed, such as an app left running for inspection, waits for a later run.
fn clear_executables(run_dir: &Path) {
    let Ok(entries) = fs::read_dir(run_dir) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.file_type().is_ok_and(|kind| kind.is_file())
            && entry.file_name().to_str().is_some_and(is_copied_executable)
        {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// The names that `Preview::replace` and `Preview::attach` give their copies, and no others.
fn is_copied_executable(name: &str) -> bool {
    name.strip_suffix(EXE_SUFFIX).is_some_and(|stem| {
        stem == "verified-bootstrap"
            || stem
                .strip_prefix("preview-")
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    })
}

/// Removes an earlier patch session's compiler snapshot and boundary report. Call it only
/// while holding the run-directory lock and with no patch session running.
///
/// The snapshot must be a real directory: a symlink or junction with its name was not made by
/// this runner, so it is refused and its target is never touched. Links found inside the
/// snapshot are removed as links, which `remove_dir_all` guarantees.
pub fn clear_patch_files(run_dir: &Path) -> Result<(), String> {
    remove_if_present(&run_dir.join("boundaries.json"))?;
    let snapshot = run_dir.join("compiler-snapshot");
    match fs::symlink_metadata(&snapshot) {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("{}: {error}", snapshot.display())),
        Ok(meta) if meta.is_dir() => {
            fs::remove_dir_all(&snapshot).map_err(|e| format!("{}: {e}", snapshot.display()))
        }
        Ok(_) => Err(format!(
            "{} is a link or a file, not this runner's snapshot; remove it or use another --run-dir",
            snapshot.display()
        )),
    }
}

fn remove_if_present(path: &Path) -> Result<(), String> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != ErrorKind::NotFound => {
            Err(format!("{}: {error}", path.display()))
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dead_runners_leftovers_are_replaced_but_a_live_owner_is_refused() {
        let dir = std::env::temp_dir().join(format!("rust-ui-live-lock-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let (lock, session) = (dir.join("runner.lock"), dir.join("session.json"));
        // Start time 1 cannot belong to a process running now, whatever reuses the PID.
        fs::write(&lock, format!("{} 1\n", std::process::id())).unwrap();
        fs::write(dir.join("stop"), "stop").unwrap();
        // No process has this PID, so the manifest belongs to an app that has exited.
        fs::write(&session, manifest(u32::MAX)).unwrap();
        let held = acquire(&dir).unwrap();
        assert_eq!(fs::read(&lock).unwrap(), held);
        assert!(!dir.join("stop").exists() && !session.exists());
        let refused = acquire(&dir).unwrap_err();
        assert!(refused.contains("owned by a running runner"), "{refused}");
        assert_eq!(fs::read(&lock).unwrap(), held);
        fs::remove_file(&lock).unwrap();

        // A session manifest naming a live process blocks the claim and releases the lock.
        fs::write(&session, manifest(std::process::id())).unwrap();
        assert!(acquire(&dir).is_err());
        assert!(!lock.exists() && session.exists());
        fs::remove_file(&session).unwrap();
        fs::remove_dir(&dir).unwrap();
    }

    #[test]
    fn a_session_written_before_the_process_with_its_pid_started_is_stale() {
        let dir = std::env::temp_dir().join(format!("rust-ui-live-pid-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let session = dir.join("session.json");
        // This process is alive, but it did not run when the manifest was written.
        fs::write(&session, manifest(std::process::id())).unwrap();
        let hour_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
        let file = OpenOptions::new().write(true).open(&session).unwrap();
        file.set_modified(hour_ago).unwrap();
        drop(file);
        acquire(&dir).unwrap();
        assert!(!session.exists());
        fs::remove_file(dir.join("runner.lock")).unwrap();
        fs::remove_dir(&dir).unwrap();
    }

    #[test]
    fn copied_executables_of_earlier_runs_are_removed_and_nothing_else() {
        let root = std::env::temp_dir().join(format!("rust-ui-live-exes-{}", std::process::id()));
        let (run, outside) = (root.join("run"), root.join("outside"));
        fs::create_dir_all(run.join("session.frames")).unwrap();
        fs::create_dir(&outside).unwrap();
        let exe = |stem: &str| format!("{stem}{EXE_SUFFIX}");
        let copies = [
            exe("preview-1764720000000000000"),
            exe("verified-bootstrap"),
        ];
        let kept = [
            exe("preview-"),
            exe("preview-12a"),
            exe("preview--12"),
            exe("my-preview-12"),
            exe("verified-bootstrap-2"),
            exe("session.frames/preview-12"),
            "preview-12.log".to_owned(),
            "state-before-cold-12.json".to_owned(),
            "state.json".to_owned(),
        ];
        for name in copies.iter().chain(&kept) {
            fs::write(run.join(name), "x").unwrap();
        }
        // The right name, but a directory and a link.
        let (folder, link) = (run.join(exe("preview-34")), run.join(exe("preview-56")));
        fs::create_dir(&folder).unwrap();
        fs::write(outside.join("keep.rs"), "keep").unwrap();
        link_dir(&outside, &link);

        // A live session refuses the claim before anything is removed.
        fs::write(run.join("session.json"), manifest(std::process::id())).unwrap();
        assert!(acquire(&run).is_err());
        assert!(copies.iter().all(|name| run.join(name).exists()));
        fs::remove_file(run.join("session.json")).unwrap();

        // An executable in use cannot be removed on Windows. The run goes on without it.
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            let used = run.join(&copies[0]);
            let open = OpenOptions::new().read(true).share_mode(0).open(&used);
            acquire(&run).unwrap();
            assert!(used.exists());
            drop(open.unwrap());
            fs::remove_file(run.join("runner.lock")).unwrap();
        }

        acquire(&run).unwrap();
        assert!(copies.iter().all(|name| !run.join(name).exists()));
        assert!(kept.iter().all(|name| run.join(name).exists()));
        assert!(folder.is_dir() && fs::symlink_metadata(&link).is_ok());
        assert!(outside.join("keep.rs").exists());

        // The link goes first, so that nothing is ever deleted through it.
        #[cfg(windows)]
        fs::remove_dir(&link).unwrap();
        #[cfg(unix)]
        fs::remove_file(&link).unwrap();
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn an_earlier_patch_session_is_cleared_but_nothing_outside_it() {
        let root = std::env::temp_dir().join(format!("rust-ui-live-clear-{}", std::process::id()));
        let (run, outside) = (root.join("run"), root.join("outside"));
        let snapshot = run.join("compiler-snapshot");
        fs::create_dir_all(snapshot.join("crates/ui")).unwrap();
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("keep.rs"), "keep").unwrap();
        fs::write(snapshot.join("crates/ui/lib.rs"), "old").unwrap();
        fs::write(run.join("boundaries.json"), "{}").unwrap();
        fs::write(run.join("state.json"), "{}").unwrap();
        link_dir(&outside, &snapshot.join("linked"));

        // A link inside the snapshot goes; what it points to stays.
        acquire(&run).unwrap();
        assert!(!snapshot.exists() && !run.join("boundaries.json").exists());
        assert!(run.join("state.json").exists() && outside.join("keep.rs").exists());
        fs::remove_file(run.join("runner.lock")).unwrap();

        // A link in place of the snapshot is refused. The run itself is not blocked.
        link_dir(&outside, &snapshot);
        assert!(clear_patch_files(&run).unwrap_err().contains("is a link"));
        acquire(&run).unwrap();
        assert!(fs::symlink_metadata(&snapshot).is_ok() && outside.join("keep.rs").exists());

        #[cfg(windows)]
        fs::remove_dir(&snapshot).unwrap();
        #[cfg(unix)]
        fs::remove_file(&snapshot).unwrap();
        for file in ["run/runner.lock", "run/state.json", "outside/keep.rs"] {
            fs::remove_file(root.join(file)).unwrap();
        }
        for dir in [&run, &outside, &root] {
            fs::remove_dir(dir).unwrap();
        }
    }

    #[cfg(unix)]
    fn link_dir(target: &Path, link: &Path) {
        std::os::unix::fs::symlink(target, link).unwrap();
    }

    /// A junction, which needs no special privilege, unlike a Windows symlink.
    #[cfg(windows)]
    fn link_dir(target: &Path, link: &Path) {
        let status = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .args([link, target])
            .stdout(std::process::Stdio::null())
            .status()
            .unwrap();
        assert!(status.success());
    }

    fn manifest(pid: u32) -> String {
        format!(r#"{{"protocol_version":1,"address":"127.0.0.1:1","token":"t","pid":{pid}}}"#)
    }
}
