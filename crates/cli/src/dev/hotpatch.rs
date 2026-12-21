//! A single qualified adapter: dx 0.7 on the Windows egui samples.
//! DX watches a compiler snapshot. Ineligible edits never reach its automatic patcher.
use super::{
    lock,
    options::Options,
    owned::{self, Identity},
    policy::{self, Sources},
};
use rust_ui_live_core::{Operation, SessionInfo, call};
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

pub struct HotSession {
    child: Child,
    pub app: Option<Identity>,
    source: PathBuf,
    roots: Vec<PathBuf>,
    snapshot: PathBuf,
    log: PathBuf,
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
        let child = Command::new(&options.dx)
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

    pub fn update(
        &mut self,
        options: &Options,
        before: &Sources,
        after: &Sources,
        stop: &AtomicBool,
    ) -> Result<(), String> {
        let changed = policy::patchable(before, after, &self.roots)?;
        let session = options.run_dir.join("session.json");
        let previous = call(&session, Operation::Inspect, None, BTreeMap::new())?
            .frame
            .ok_or("Host cannot acknowledge code updates")?;
        let offset = fs::metadata(&self.log).map_err(|e| e.to_string())?.len() as usize;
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
                return Ok(());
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

    fn failed_since(&self, offset: usize) -> bool {
        let bytes = fs::read(&self.log).unwrap_or_default();
        let text = String::from_utf8_lossy(bytes.get(offset..).unwrap_or_default());
        text.contains("Build failed")
            || text.contains("could not compile")
            || text.contains("error: ")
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
