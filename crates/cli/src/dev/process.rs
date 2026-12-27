use super::{
    events,
    exit::Exit,
    options::Options,
    owned::{App, Identity},
};
use rust_ui_live_core::{Operation, SessionInfo, call};
use std::{
    collections::BTreeMap,
    fs::{self, OpenOptions},
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[path = "build.rs"]
mod build;

pub struct Preview {
    pub options: Options,
    lock: Vec<u8>,
    app: Option<App>,
    good: Option<PathBuf>,
    built: Option<PathBuf>,
    deferred: bool,
    /// The app has started properly, and the runner has asked it to close. Both end with it.
    confirmed: bool,
    asked: bool,
    exit: Option<Exit>,
}

impl Preview {
    pub fn new(mut options: Options) -> Result<Self, String> {
        fs::create_dir_all(&options.run_dir).map_err(|e| e.to_string())?;
        options.run_dir = options.run_dir.canonicalize().map_err(|e| e.to_string())?;
        let lock = super::lock::acquire(&options.run_dir)?;
        let result = Self {
            options,
            lock,
            app: None,
            good: None,
            built: None,
            deferred: false,
            confirmed: false,
            asked: false,
            exit: None,
        };
        if result.options.sample && !result.options.run_dir.join("live.json").exists() {
            fs::write(
                result.options.run_dir.join("live.json"),
                include_bytes!("../../../sample/defaults.json"),
            )
            .map_err(|e| e.to_string())?;
        }
        Ok(result)
    }

    pub fn attach(&mut self, identity: Identity) -> Result<(), String> {
        self.app = Some(App::Attached(identity));
        // A patch is in-memory only. Keep the initial verified executable as a bounded recovery fallback.
        let path =
            super::owned::executable(identity).ok_or("Cannot identify owned preview executable")?;
        let saved = self.options.run_dir.join(format!(
            "verified-bootstrap{}",
            std::env::consts::EXE_SUFFIX
        ));
        fs::copy(path, &saved).map_err(|e| e.to_string())?;
        if let Some(old) = self.good.replace(saved.clone())
            && old != saved
        {
            let _ = fs::remove_file(old);
        }
        Ok(())
    }

    pub fn has_app(&self) -> bool {
        self.app.is_some()
    }

    pub fn running(&mut self) -> Result<bool, String> {
        let Some(app) = self.app.as_mut() else {
            return Ok(false);
        };
        if app.alive()? {
            return Ok(true);
        }
        let pid = app.pid();
        let succeeded = app.succeeded();
        self.app = None;
        let path = self.options.run_dir.join("session.json");
        self.exit = Exit::of(
            std::mem::take(&mut self.confirmed),
            std::mem::take(&mut self.asked),
            path.exists(),
            succeeded,
        );
        if path.exists() {
            let info: SessionInfo =
                serde_json::from_slice(&fs::read(&path).map_err(|e| e.to_string())?)
                    .map_err(|e| e.to_string())?;
            if info.pid != pid {
                return Err(
                    "Dead preview's session was replaced by another owner; refusing takeover"
                        .into(),
                );
            }
            fs::remove_file(path).map_err(|e| e.to_string())?;
        }
        Ok(false)
    }

    /// The app has answered and is the one the user sees. An app that ends before this failed
    /// to start, however it ended.
    pub fn confirm(&mut self) {
        self.confirmed = true;
        self.exit = None;
    }

    /// Whether the user closed the app that ran last. `succeeded` is asked once, and only if
    /// dx started the app.
    pub fn closed_by_user(&mut self, succeeded: impl FnOnce() -> bool) -> bool {
        if self.exit == Some(Exit::Unconfirmed) {
            self.exit = succeeded().then_some(Exit::Closed);
        }
        self.exit == Some(Exit::Closed)
    }

    fn stop_child(&mut self) -> Result<bool, String> {
        if !self.running()? {
            return Ok(true);
        }
        let path = self.options.run_dir.join("session.json");
        let info: SessionInfo =
            serde_json::from_slice(&fs::read(&path).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        if Some(info.pid) != self.app.as_ref().map(App::pid) {
            return Err("Session does not belong to this runner's app; leaving it running".into());
        }
        let current = call(&path, Operation::Inspect, None, BTreeMap::new())?;
        if !current.ok {
            return Err("Could not inspect owned preview".into());
        }
        if current.state.dirty {
            if !self.deferred {
                println!(
                    "Save or revert the presentation preview before restarting. Previous app kept."
                );
                events::record(
                    &self.options.run_dir,
                    "restart",
                    "deferred",
                    "Unsaved presentation preview is protected",
                )?;
                self.deferred = true;
            }
            return Ok(false);
        }
        // Set first: without an answer, the app may still have accepted the request.
        self.asked = true;
        if !call(
            &path,
            Operation::Close,
            Some(current.state.revision),
            BTreeMap::new(),
        )?
        .ok
        {
            self.asked = false;
            return Ok(false);
        }
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            if !self.running()? {
                return Ok(true);
            }
            thread::sleep(Duration::from_millis(25));
        }
        Err("Preview did not close in time; leaving its process intact".into())
    }

    /// The runner is ending and reports an unsaved preview itself: no restart is deferred.
    pub fn stopping(&mut self) {
        self.deferred = true;
    }

    /// Closes the owned app, before a patch session launches its own or the runner ends.
    /// `false` means an unsaved preview keeps it open; the caller asks again later.
    pub fn close(&mut self) -> Result<bool, String> {
        let closed = self.stop_child()?;
        if closed {
            self.deferred = false;
        }
        Ok(closed)
    }

    pub fn replace(&mut self) -> Result<bool, String> {
        // A deferred preview may remain open for minutes. Do not copy an executable every tick.
        if self.deferred && self.running()? {
            let path = self.options.run_dir.join("session.json");
            let info: SessionInfo =
                serde_json::from_slice(&fs::read(&path).map_err(|e| e.to_string())?)
                    .map_err(|e| e.to_string())?;
            if Some(info.pid) != self.app.as_ref().map(App::pid) {
                return Err("Session changed owner during deferred restart".into());
            }
            let response = call(&path, Operation::Inspect, None, BTreeMap::new())?;
            if !response.ok {
                return Err("Could not inspect deferred preview".into());
            }
            if response.state.dirty {
                return Ok(false);
            }
        }
        let built = self.built.as_ref().ok_or("No successful build")?;
        let suffix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_nanos();
        let next = self
            .options
            .run_dir
            .join(format!("preview-{suffix}{}", std::env::consts::EXE_SUFFIX));
        fs::copy(built, &next).map_err(|e| e.to_string())?;
        match self.stop_child() {
            Ok(true) => {}
            kept => {
                // The old app stays, and the next attempt copies the executable again.
                let _ = fs::remove_file(next);
                return kept;
            }
        }
        self.deferred = false;
        if let Err(error) = self.start(&next, "restore") {
            self.discard_unless_running(&next);
            return Err(error);
        }
        if let Some(old) = self.good.replace(next.clone())
            && old != next
        {
            let _ = fs::remove_file(old);
        }
        events::record(
            &self.options.run_dir,
            "restart",
            "applied",
            "New process acknowledged its session; host controls restoration",
        )?;
        Ok(true)
    }

    /// Launches with restoration. A sample that exits is tried once more without it.
    fn start(&mut self, executable: &std::path::Path, step: &str) -> Result<(), String> {
        match self.launch(executable, false) {
            Err(error) if self.options.sample && !self.running()? => {
                events::record(&self.options.run_dir, step, "failed", &error)?;
                self.cold_start(executable)
            }
            result => result,
        }
    }

    /// Removes a copied executable that failed to start. An app left running for inspection
    /// keeps its file; the next run removes it.
    fn discard_unless_running(&mut self, executable: &std::path::Path) {
        if matches!(self.running(), Ok(false)) {
            let _ = fs::remove_file(executable);
        }
    }

    fn cold_start(&mut self, executable: &std::path::Path) -> Result<(), String> {
        let state = self.options.run_dir.join("state.json");
        if state.exists() {
            let suffix = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(|e| e.to_string())?
                .as_nanos();
            let backup = self
                .options
                .run_dir
                .join(format!("state-before-cold-{suffix}.json"));
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&backup)
                .map_err(|e| e.to_string())?;
            file.write_all(&fs::read(state).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        }
        events::record(
            &self.options.run_dir,
            "cold-start",
            "trying",
            "Retrying the sample without optional restoration; previous state is backed up before telemetry can replace it",
        )?;
        self.launch(executable, true)
    }

    fn launch(&mut self, executable: &std::path::Path, cold: bool) -> Result<(), String> {
        if self.options.run_dir.join("session.json").exists() {
            return Err("Session remains; refusing takeover".into());
        }
        let log = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.options.run_dir.join("app.log"))
            .map_err(|e| e.to_string())?;
        let mut args = self.options.app_args();
        if cold && let Some(index) = args.iter().position(|a| a == "--restore-state") {
            args.remove(index);
            if index < args.len() {
                args.remove(index);
            }
        }
        let mut command = Command::new(executable);
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0000_0200);
        }
        let child = command
            .args(args)
            .current_dir(
                self.options
                    .manifest
                    .parent()
                    .ok_or("Manifest has no parent")?,
            )
            .stdout(Stdio::from(log.try_clone().map_err(|e| e.to_string())?))
            .stderr(Stdio::from(log))
            .spawn()
            .map_err(|e| format!("Cannot start preview: {e}"))?;
        let pid = child.id();
        self.app = Some(App::Child(child));
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            if !self.running()? {
                return Err("Preview exited during startup; see app.log".into());
            }
            let path = self.options.run_dir.join("session.json");
            if let Ok(bytes) = fs::read(&path)
                && let Ok(info) = serde_json::from_slice::<SessionInfo>(&bytes)
            {
                if info.pid != pid {
                    return Err("Unexpected session owner during startup".into());
                }
                if let Ok(response) = call(&path, Operation::Inspect, None, BTreeMap::new())
                    && response.ok
                    && (response.observation.is_some() || response.frame.is_some())
                {
                    println!(
                        "Preview {pid} running. Run directory: {}",
                        self.options.run_dir.display()
                    );
                    return Ok(());
                }
            }
            thread::sleep(Duration::from_millis(50));
        }
        Err("New app did not acknowledge startup; left running for inspection, not replaced or killed".into())
    }

    pub fn recover(&mut self) -> Result<bool, String> {
        if self.running()? {
            return Ok(true);
        }
        let Some(good) = self.good.clone() else {
            return Ok(false);
        };
        events::record(
            &self.options.run_dir,
            "last-good",
            "trying",
            "Restoring the most recent verified executable on disk; in-memory-only patches are not in this file",
        )?;
        self.start(&good, "last-good-restore")?;
        events::record(
            &self.options.run_dir,
            "last-good",
            "applied",
            "Showing the previous verified source version; waiting for a corrected save",
        )?;
        Ok(true)
    }

    pub fn shutdown(&mut self) {
        match self.stop_child() {
            Ok(true) => println!("Source watcher stopped."),
            Ok(false) => println!(
                "Source watcher stopped. Unsaved preview left running; save or revert, then close it."
            ),
            Err(error) => eprintln!("Source watcher stopped. {error}"),
        }
    }
}

impl Drop for Preview {
    fn drop(&mut self) {
        let path = self.options.run_dir.join("runner.lock");
        if fs::read(&path).ok().as_deref() == Some(&self.lock) {
            let _ = fs::remove_file(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_that_cannot_start_leaves_no_executable_unless_its_app_still_runs() {
        let dir = std::env::temp_dir().join(format!("rust-ui-live-start-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let options = Options::parse(vec![
            "--manifest-path".into(),
            concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml").into(),
            "--package".into(),
            "app".into(),
            "--run-dir".into(),
            dir.to_str().unwrap().into(),
            "--".into(),
            "{session}".into(),
        ]);
        let mut preview = Preview::new(options.unwrap().unwrap()).unwrap();
        let built = dir.join("built");
        fs::write(&built, "not a program").unwrap();
        preview.built = Some(built);
        let error = preview.replace().unwrap_err();
        assert!(error.contains("Cannot start preview"), "{error}");
        let copies = fs::read_dir(&dir)
            .unwrap()
            .filter(|entry| {
                let name = entry.as_ref().unwrap().file_name();
                name.to_string_lossy().starts_with("preview-")
            })
            .count();
        assert_eq!(copies, 0);

        // This process stands in for an app that runs but never opened its session.
        let copy = dir.join("preview-1");
        fs::write(&copy, "x").unwrap();
        preview.app = Identity::get(std::process::id()).map(App::Attached);
        preview.discard_unless_running(&copy);
        assert!(copy.exists());
        preview.app = None;
        preview.discard_unless_running(&copy);
        assert!(!copy.exists());

        drop(preview);
        fs::remove_dir_all(&dir).unwrap();
    }
}
