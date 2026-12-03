use super::options::Options;
use rust_ui_live_core::{Operation, SessionInfo, call};
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{BufRead, BufReader, Write},
    path::PathBuf,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub struct Preview {
    pub options: Options,
    lock: Vec<u8>,
    child: Option<Child>,
    executable: Option<PathBuf>,
    built: Option<PathBuf>,
    deferred: bool,
}

impl Preview {
    pub fn new(mut options: Options) -> Result<Self, String> {
        fs::create_dir_all(&options.run_dir).map_err(|e| e.to_string())?;
        options.run_dir = options.run_dir.canonicalize().map_err(|e| e.to_string())?;
        if options.run_dir.join("session.json").exists() || options.run_dir.join("stop").exists() {
            return Err("Run directory contains a session or stop file; use a fresh directory or finish that session first".into());
        }
        let lock = format!("{} {:?}\n", std::process::id(), SystemTime::now()).into_bytes();
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(options.run_dir.join("runner.lock"))
            .map_err(|e| format!("Run directory already owned, or inaccessible: {e}"))?;
        file.write_all(&lock).map_err(|e| e.to_string())?;
        let result = Self {
            options,
            lock,
            child: None,
            executable: None,
            built: None,
            deferred: false,
        };
        if result.options.sample && !result.options.run_dir.join("live.json").exists() {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(result.options.run_dir.join("live.json"))
                .map_err(|e| e.to_string())?;
            file.write_all(include_bytes!("../../../sample/defaults.json"))
                .map_err(|e| e.to_string())?;
        }
        Ok(result)
    }

    pub fn build(&mut self) -> Result<bool, String> {
        let path = self.options.run_dir.join("build.log");
        let log = File::create(&path).map_err(|e| e.to_string())?;
        println!("Building {} with Cargo (-j 8)...", self.options.package);
        let status = Command::new("cargo")
            .current_dir(
                self.options
                    .manifest
                    .parent()
                    .ok_or("Manifest has no parent")?,
            )
            .args([
                "build",
                "--locked",
                "-j",
                "8",
                "--message-format=json-render-diagnostics",
                "--manifest-path",
            ])
            .arg(&self.options.manifest)
            .arg("--package")
            .arg(&self.options.package)
            .arg("--bin")
            .arg(&self.options.binary)
            .stdout(Stdio::from(log.try_clone().map_err(|e| e.to_string())?))
            .stderr(Stdio::from(log))
            .status()
            .map_err(|e| format!("Cannot start Cargo: {e}"))?;
        if !status.success() {
            self.built = None;
            println!(
                "Build failed; previous preview kept. See {}",
                path.display()
            );
            return Ok(false);
        }
        let mut executable = None;
        for line in BufReader::new(File::open(&path).map_err(|e| e.to_string())?).lines() {
            if let Ok(value) =
                serde_json::from_str::<serde_json::Value>(&line.map_err(|e| e.to_string())?)
                && value["reason"] == "compiler-artifact"
                && value["target"]["name"] == self.options.binary
                && let Some(path) = value["executable"].as_str()
            {
                executable = Some(PathBuf::from(path));
            }
        }
        self.built =
            Some(executable.ok_or("Cargo succeeded but did not report the requested executable")?);
        Ok(true)
    }

    /// Stop only our own child through its authenticated session. Never discard dirty data.
    fn stop_child(&mut self) -> Result<bool, String> {
        let Some(child) = self.child.as_mut() else {
            return Ok(true);
        };
        if child.try_wait().map_err(|e| e.to_string())?.is_some() {
            return Ok(true);
        }
        let path = self.options.run_dir.join("session.json");
        let info: SessionInfo = serde_json::from_slice(
            &fs::read(&path).map_err(|e| format!("Waiting for owned session: {e}"))?,
        )
        .map_err(|e| e.to_string())?;
        if info.pid != child.id() {
            return Err(
                "Session does not belong to this runner's child; leaving it running".into(),
            );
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
                self.deferred = true;
            }
            return Ok(false);
        }
        let closed = call(
            &path,
            Operation::Close,
            Some(current.state.revision),
            BTreeMap::new(),
        )?;
        if !closed.ok {
            return Ok(false);
        }
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            if child.try_wait().map_err(|e| e.to_string())?.is_some() {
                return Ok(true);
            }
            thread::sleep(Duration::from_millis(25));
        }
        Err("Preview did not close in time; leaving its process and executable intact".into())
    }

    pub fn replace(&mut self) -> Result<bool, String> {
        if let Some(child) = &self.child {
            let path = self.options.run_dir.join("session.json");
            let info: SessionInfo =
                serde_json::from_slice(&fs::read(&path).map_err(|e| e.to_string())?)
                    .map_err(|e| e.to_string())?;
            if info.pid != child.id() {
                return Err("Session does not belong to this runner's child".into());
            }
            let state = call(&path, Operation::Inspect, None, BTreeMap::new())?;
            if state.state.dirty {
                if !self.deferred {
                    println!(
                        "Save or revert the presentation preview before restarting. Previous app kept."
                    );
                    self.deferred = true;
                }
                return Ok(false);
            }
        }
        // Stage the new executable before asking the current app to close.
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
            Ok(false) => {
                let _ = fs::remove_file(next);
                return Ok(false);
            }
            Err(error) => {
                let _ = fs::remove_file(next);
                return Err(error);
            }
        }
        if let Some(previous) = self.executable.take() {
            let _ = fs::remove_file(previous);
        }
        self.child = None;
        // A normal host drop must remove its manifest. Refuse to take over a leftover.
        if self.options.run_dir.join("session.json").exists() {
            let _ = fs::remove_file(next);
            return Err("Old session manifest remains; refusing to start over it".into());
        }
        let log = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.options.run_dir.join("app.log"))
            .map_err(|e| e.to_string())?;
        let mut command = Command::new(&next);
        // Ctrl+C belongs to the runner. A terminal must not kill a dirty preview
        // before the runner can ask the app whether it is safe to close.
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0000_0200); // CREATE_NEW_PROCESS_GROUP
        }
        let child = command
            .args(self.options.app_args())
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
        println!(
            "Preview {} running. Source saves rebuild; presentation files reload. Run directory: {}",
            child.id(),
            self.options.run_dir.display()
        );
        self.child = Some(child);
        self.executable = Some(next);
        self.deferred = false;
        Ok(true)
    }

    pub fn check_child(&mut self) -> Result<(), String> {
        if let Some(child) = &mut self.child
            && let Some(status) = child.try_wait().map_err(|e| e.to_string())?
        {
            return Err(format!(
                "Preview exited ({status}); see app.log. Runner stopped."
            ));
        }
        Ok(())
    }

    pub fn shutdown(&mut self) {
        match self.stop_child() {
            Ok(true) => {
                if let Some(path) = self.executable.take() {
                    let _ = fs::remove_file(path);
                }
                println!("Source watcher stopped.");
            }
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
