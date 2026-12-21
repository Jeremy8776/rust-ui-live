//! A single qualified adapter: dx 0.7 on the Windows egui samples.
//! DX watches a compiler snapshot. Ineligible edits never reach its automatic patcher.
use super::{
    lock,
    options::Options,
    owned::{self, Identity},
    policy::{self, Sources, Verdict},
};
use crate::frame;
use rust_ui_live_core::{FrameInfo, Operation, SessionInfo, call};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

/// The qualified packages, each with the source directories whose edits may be patched.
/// The library sample's second root is a library crate: its boundaries have public symbols.
const QUALIFIED: [(&str, &[&str]); 2] = [
    ("rust-ui-live-demo", &["examples/egui-preview/src"]),
    (
        "rust-ui-live-library-demo",
        &["examples/egui-library/src", "examples/egui-library/ui/src"],
    ),
];

/// How long dx must have no build running before it counts as idle: after it logged the end
/// of its last build, and without that message (it starts no build for an edit it sees no change in).
const QUIET: Duration = Duration::from_millis(300);
const QUIET_UNLOGGED: Duration = Duration::from_secs(3);
const IDLE_LIMIT: Duration = Duration::from_secs(10);

pub struct HotSession {
    child: Child,
    pub app: Option<Identity>,
    source: PathBuf,
    roots: Vec<PathBuf>,
    snapshot: PathBuf,
    log: PathBuf,
    /// Log length when source was last written to the snapshot, which makes dx build.
    asked: Option<usize>,
    stopped: bool,
}

impl HotSession {
    pub fn launch(options: &Options, inputs: &Sources) -> Result<Self, String> {
        let roots = QUALIFIED
            .iter()
            .find(|(package, _)| cfg!(windows) && options.sample && options.package == *package)
            .map(|(_, roots)| *roots)
            .ok_or("No qualified hot-patch adapter for this host/platform")?;
        let source = options
            .manifest
            .parent()
            .ok_or("Manifest has no directory")?
            .to_path_buf();
        let snapshot = options.run_dir.join("compiler-snapshot");
        // An earlier session in this run, or a leftover the runner could not clear at start.
        lock::clear_patch_files(&options.run_dir)?;
        let args = options
            .app_args()
            .into_iter()
            .map(|a| {
                a.into_string()
                    .map_err(|_| "Non-Unicode arguments need the rebuild backend")
            })
            .collect::<Result<Vec<_>, _>>()?;
        if args
            .iter()
            .any(|a| a.chars().any(char::is_whitespace) || a.contains(['\'', '"']))
        {
            return Err("This dx adapter does not qualify quoted/space-containing app arguments; using the native rebuild backend".into());
        }
        fs::create_dir(&snapshot).map_err(|e| e.to_string())?;
        // Only the known sample workspace's build inputs; no .git, runtime data or tools.
        for name in ["Cargo.toml", "Cargo.lock", "crates", "examples"] {
            copy(&source.join(name), &snapshot.join(name))?;
        }
        for (path, bytes) in inputs {
            if let Ok(relative) = path.strip_prefix(&source) {
                let dest = snapshot.join(relative);
                if let Some(parent) = dest.parent() {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                fs::write(dest, bytes).map_err(|e| e.to_string())?;
            }
        }
        let log = options.run_dir.join("hotpatch.log");
        let file = File::create(&log).map_err(|e| e.to_string())?;
        let features = options
            .features
            .as_ref()
            .map_or_else(|| "hotpatch".to_owned(), |f| format!("hotpatch,{f}"));
        let mut command = Command::new(&options.dx);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // CREATE_NEW_PROCESS_GROUP, as for a natively launched app. Otherwise Ctrl+C in the
            // runner's terminal also reaches dx and the app, and ends an unsaved preview.
            command.creation_flags(0x0000_0200);
        }
        let child = command
            .current_dir(&snapshot)
            .args([
                "serve",
                "--hot-patch",
                "--windows",
                "--interactive=false",
                "--locked",
                "--offline",
                "-p",
                &options.package,
                "--bin",
                &options.binary,
                "--features",
                &features,
                "--session-cache-dir",
            ])
            .arg(options.run_dir.join("patch-cache"))
            .arg(format!("--args={}", args.join(" ")))
            .env("CARGO_BUILD_JOBS", "8")
            .env("CARGO_TARGET_DIR", source.join("target"))
            .stdout(Stdio::from(file.try_clone().map_err(|e| e.to_string())?))
            .stderr(Stdio::from(file))
            .spawn()
            .map_err(|e| format!("Hot-patch tool unavailable: {e}"))?;
        Ok(Self {
            child,
            app: None,
            roots: roots.iter().map(|root| source.join(root)).collect(),
            source,
            snapshot,
            log,
            asked: None,
            stopped: false,
        })
    }

    pub fn ready(&mut self, options: &Options, stop: &AtomicBool) -> Result<(), String> {
        let deadline = Instant::now() + Duration::from_secs(90);
        while Instant::now() < deadline
            && !stop.load(Ordering::Relaxed)
            && !options.run_dir.join("stop").exists()
        {
            if self.child.try_wait().map_err(|e| e.to_string())?.is_some() {
                return Err("Hot-patch supervisor exited during startup".into());
            }
            if let Ok(bytes) = fs::read(options.run_dir.join("session.json"))
                && let Ok(info) = serde_json::from_slice::<SessionInfo>(&bytes)
                && self.app.is_none()
                && owned::owns(&self.child, info.pid)
            {
                self.app = Identity::get(info.pid);
            }
            if self.app.is_some()
                && let Ok(response) = call(
                    &options.run_dir.join("session.json"),
                    Operation::Inspect,
                    None,
                    BTreeMap::new(),
                )
                && response
                    .frame
                    .is_some_and(|f| Some(f.pid) == self.app.map(|a| a.pid))
            {
                return Ok(());
            }
            if self.failed_since(0) {
                return Err("Hot-patch startup build failed; see hotpatch.log".into());
            }
            thread::sleep(Duration::from_millis(100));
        }
        Err("Hot-patch startup did not produce a verified app frame".into())
    }

    pub fn classify(&self, before: &Sources, after: &Sources) -> Verdict {
        policy::classify(before, after, &self.roots)
    }

    /// Compiles and loads an eligible edit. Returns what it did to the captured pixels. Any
    /// error is a failure of the patch backend, not of the edit's eligibility.
    pub fn apply(
        &mut self,
        options: &Options,
        changed: Vec<PathBuf>,
        after: &Sources,
        stop: &AtomicBool,
    ) -> Result<String, String> {
        let session = options.run_dir.join("session.json");
        let previous = baseline(&session)?;
        let offset = fs::metadata(&self.log).map_err(|e| e.to_string())?.len() as usize;
        self.asked = Some(offset);
        for path in changed {
            let relative = path.strip_prefix(&self.source).map_err(|e| e.to_string())?;
            fs::write(self.snapshot.join(relative), &after[&path]).map_err(|e| e.to_string())?;
        }
        let deadline = Instant::now() + options.patch_timeout;
        while Instant::now() < deadline
            && !stop.load(Ordering::Relaxed)
            && !options.run_dir.join("stop").exists()
        {
            if self.app.is_none_or(|a| !a.alive()) {
                return Err("Preview exited during hot-patching".into());
            }
            if let Ok(response) = call(&session, Operation::Inspect, None, BTreeMap::new())
                && let Some(frame) = response.frame
                && frame.pid == previous.pid
                && frame.meta.patch > previous.meta.patch
                && frame.seq > previous.seq
            {
                return Ok(pixels(frame, previous));
            }
            if self.failed_since(offset) {
                return Err("Patch compilation failed; see hotpatch.log".into());
            }
            if self.child.try_wait().map_err(|e| e.to_string())?.is_some() {
                return Err("Patch supervisor exited".into());
            }
            thread::sleep(Duration::from_millis(100));
        }
        Err("Patch was not acknowledged by the app before the timeout".into())
    }

    fn log_since(&self, offset: usize) -> String {
        let bytes = fs::read(&self.log).unwrap_or_default();
        String::from_utf8_lossy(bytes.get(offset..).unwrap_or_default()).into_owned()
    }

    fn failed_since(&self, offset: usize) -> bool {
        dx_failed(&self.log_since(offset))
    }

    pub fn app_alive(&self) -> bool {
        self.app.is_some_and(Identity::alive)
    }

    /// Ends dx's own builds and leaves dx running without work, so that the app's output pipes
    /// stay open while Cargo runs. Idle dx builds only when its snapshot changes, and only
    /// `apply` changes that. `false` if dx did not become idle; the caller must then stop it.
    pub fn idle(&mut self) -> Result<bool, String> {
        let deadline = Instant::now() + IDLE_LIMIT;
        let mut quiet = Instant::now();
        while Instant::now() < deadline {
            if !self.app_alive() || self.child.try_wait().map_err(|e| e.to_string())?.is_some() {
                return Ok(false);
            }
            if owned::stop_builds(&self.child, self.app) > 0 {
                quiet = Instant::now();
            }
            let ended = self.asked.is_none_or(|at| dx_ended(&self.log_since(at)));
            if quiet.elapsed() >= if ended { QUIET } else { QUIET_UNLOGGED } {
                return Ok(true);
            }
            thread::sleep(Duration::from_millis(50));
        }
        Ok(false)
    }

    pub fn detach(&mut self) -> Result<(), String> {
        if !self.stopped {
            owned::stop_compilers(&mut self.child, self.app)?;
            self.stopped = true;
        }
        Ok(())
    }
}

impl Drop for HotSession {
    fn drop(&mut self) {
        if !self.stopped {
            let _ = self.detach();
        }
    }
}

/// The frame to compare a patch with. A fresh capture keeps typing and clicks made since the
/// last stored frame out of the comparison; a host that does not answer in time still has
/// that stored frame.
fn baseline(session: &Path) -> Result<FrameInfo, String> {
    let stored = call(session, Operation::Inspect, None, BTreeMap::new())?
        .frame
        .ok_or("Host cannot acknowledge code updates")?;
    let asked = call(session, Operation::Capture, None, BTreeMap::new()).is_ok_and(|r| r.ok);
    if asked && let Ok(fresh) = frame::wait(session, Some(stored.seq), Duration::from_secs(2)) {
        return Ok(fresh);
    }
    Ok(stored)
}

/// Compares the acknowledged frame with the one from before the edit, not with whichever
/// frame the host stored last.
fn pixels(after: FrameInfo, before: FrameInfo) -> String {
    let pair = FrameInfo {
        previous: Some(before.path),
        ..after
    };
    match frame::compare(&pair) {
        Ok((Some(diff), _)) => frame::describe(&diff),
        Ok((None, _)) => "Pixels not compared: the earlier frame is no longer stored".into(),
        Err(error) => format!("Pixels not compared: {error}"),
    }
}

/// Whether dx itself reported a failure. The log also holds the app's own output, one line
/// per message with the same `12.34s ERROR ` prefix, and compiler output quoted by dx. So only
/// dx's own messages count, and only directly after that prefix.
fn dx_failed(log: &str) -> bool {
    log.lines().any(|line| {
        message(&plain(line), " ERROR ").is_some_and(|text| {
            [
                "Build failed: ",
                "Failed to hot-patch app: ",
                "Failed to open app: ",
            ]
            .iter()
            .any(|own| text.starts_with(own))
        })
    })
}

/// Whether the last build that dx reported on has ended, well or badly. After some patch
/// failures dx starts a full rebuild by itself, which is a new build.
fn dx_ended(log: &str) -> bool {
    let mut ended = false;
    for line in log.lines() {
        let line = plain(line);
        if let Some(text) = message(&line, " ERROR ") {
            ended |=
                text.starts_with("Build failed: ") || text.starts_with("Failed to hot-patch app: ");
        } else if let Some(text) = message(&line, "  INFO ") {
            ended |= text.starts_with("Hot-patching: ") && text.contains(" took ");
            ended &= !text.starts_with("Starting full rebuild: ");
        }
    }
    ended
}

/// The text after dx's `12.34s LEVEL ` prefix, from a line without colours.
fn message<'a>(line: &'a str, level: &str) -> Option<&'a str> {
    let (time, text) = line.trim_start().split_once(level)?;
    time.strip_suffix('s')?.parse::<f64>().ok()?;
    Some(text)
}

/// Removes terminal colour sequences (`ESC [ ... m`).
fn plain(line: &str) -> String {
    let mut parts = line.split("\u{1b}[");
    let mut text = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        text.push_str(part.split_once('m').map_or(part, |(_, rest)| rest));
    }
    text
}

fn copy(source: &Path, destination: &Path) -> Result<(), String> {
    let meta = fs::symlink_metadata(source).map_err(|e| e.to_string())?;
    if meta.file_type().is_symlink() {
        return Err("Symlinked build input needs the rebuild backend".into());
    }
    if meta.is_file() {
        fs::copy(source, destination).map_err(|e| e.to_string())?;
    } else if meta.is_dir() {
        fs::create_dir_all(destination).map_err(|e| e.to_string())?;
        for entry in fs::read_dir(source).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            if ["target", ".local", ".git", ".worktrees", "node_modules"]
                .iter()
                .any(|name| entry.file_name() == *name)
            {
                continue;
            }
            copy(&entry.path(), &destination.join(entry.file_name()))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // The formats are from dx 0.7.11 logs.
    #[test]
    fn only_dx_reporting_its_own_failure_counts_as_a_failed_patch() {
        assert!(dx_failed(
            "  9.37s ERROR \u{1b}[31mBuild failed\u{1b}[0m: Failed to replay workspace crate 'ui'"
        ));
        assert!(dx_failed("  9.37s ERROR Failed to hot-patch app: no cache"));
        for app_output in [
            " 11.75s ERROR error: app stderr",
            " 11.75s  INFO error: app stdout",
            " 11.75s ERROR upload: Build failed: 500 from server",
            " 11.75s  INFO could not compile the shader, using the fallback",
            "Build failed: printed without dx's prefix",
            " 11.75s  INFO Hot-patching: \u{1b}[32mui\\src\\live.rs\u{1b}[0m took 1799ms",
        ] {
            assert!(!dx_failed(app_output), "{app_output}");
        }
    }

    #[test]
    fn a_dx_build_has_ended_only_when_dx_says_so_and_started_no_other() {
        let patched =
            " 11.75s  INFO Hot-patching: \u{1b}[32mui\\src\\live.rs\u{1b}[0m took 1799ms\n";
        let failed = "  9.37s ERROR \u{1b}[31mBuild failed\u{1b}[0m: Failed to replay 'ui'\n";
        let rejected = "  9.37s ERROR Failed to hot-patch app: no cache\n";
        let rebuild = "  9.37s  INFO Starting full rebuild: no cache\n";
        let app = " 11.75s  INFO app stdout\n 11.75s ERROR app stderr\n";
        assert!(!dx_ended(""));
        assert!(!dx_ended(app));
        for ended in [patched, failed, rejected] {
            assert!(dx_ended(&format!("{app}{ended}{app}")), "{ended}");
        }
        assert!(!dx_ended(&format!("{rejected}{rebuild}{app}")));
        assert!(dx_ended(&format!("{rejected}{rebuild}{app}{failed}")));
    }
}
