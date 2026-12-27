//! The dx 0.7 adapter for Windows apps whose patchable source directories are configured.
//! DX watches a compiler snapshot. Ineligible edits never reach its automatic patcher.
//! The app must connect to dx, own a Rust UI Live session and capture frames; without a
//! frame from the app, a session never becomes ready and the runner rebuilds instead.
use super::{
    dx_log::{self, Failed},
    events::shown,
    lock,
    options::Options,
    owned::{self, Identity},
    policy::{self, Sources, Verdict},
    snapshot::{Snapshot, Workspace},
    stopping,
};
use crate::frame;
use rust_ui_live_core::{FrameInfo, Operation, SessionInfo, call};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::atomic::AtomicBool,
    thread,
    time::{Duration, Instant},
};

/// How long dx must have no build running before it counts as idle: after it logged the end
/// of its last build, and without that message (it starts no build for an edit it sees no change in).
const QUIET: Duration = Duration::from_millis(300);
const QUIET_UNLOGGED: Duration = Duration::from_secs(3);
const IDLE_LIMIT: Duration = Duration::from_secs(10);
/// How long a new session may have neither a build running nor a captured frame.
const START_LIMIT: Duration = Duration::from_secs(90);

/// A limit on waiting for the app that does not count time spent compiling. How long a
/// compiler needs depends on the app: minutes for a first build, many seconds for a patch.
struct Patience {
    limit: Duration,
    since: Instant,
    looked: Instant,
}

impl Patience {
    fn new(limit: Duration) -> Self {
        let now = Instant::now();
        Self {
            limit,
            since: now,
            looked: now,
        }
    }

    /// Call often: it asks `compiling`, which lists every process, only once a second.
    fn ended(&mut self, compiling: impl FnOnce() -> bool) -> bool {
        if self.looked.elapsed() >= Duration::from_secs(1) {
            self.looked = Instant::now();
            if compiling() {
                self.since = self.looked;
            }
        }
        self.since.elapsed() >= self.limit
    }
}

/// Why a session start or an edit did not end in an app that shows the new code. These need
/// different answers, so they are not one message.
#[derive(Debug)]
pub enum Failure {
    /// The user stopped the runner. Nothing failed.
    Stopped,
    /// dx could not build the code. Usually a type error, but it can be dx itself.
    Compile,
    /// The app ended: closed by the user, or crashed.
    AppExited,
    /// Anything else: a timeout, the supervisor, or loading the patch.
    Backend(String),
}

impl From<String> for Failure {
    fn from(reason: String) -> Self {
        Self::Backend(reason)
    }
}

pub struct HotSession {
    child: Child,
    pub app: Option<Identity>,
    snapshot: Snapshot,
    log: PathBuf,
    /// Log length when source was last written to the snapshot, which makes dx build.
    asked: Option<usize>,
    stopped: bool,
}

impl HotSession {
    pub fn launch(options: &Options, inputs: &Sources) -> Result<Self, String> {
        if options.patch_roots.is_empty() {
            return Err("No hot-patch source is configured for this app; name its UI source directory with --patch-root".into());
        }
        if !cfg!(windows) {
            return Err("Hot-patching is only qualified on Windows".into());
        }
        let workspace = Workspace::of(&options.manifest)?;
        if let Some(outside) = options
            .patch_roots
            .iter()
            .find(|root| !root.starts_with(&workspace.root))
        {
            return Err(format!(
                "--patch-root {} is outside the app's workspace",
                shown(outside)
            ));
        }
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
        let snapshot = Snapshot::create(
            &workspace,
            options.run_dir.join("compiler-snapshot"),
            &options.run_dir,
            inputs,
        )?;
        snapshot.check_dependencies(&options.manifest)?;
        workspace.clear_empty_archives()?;
        let log = options.run_dir.join("hotpatch.log");
        let file = File::create(&log).map_err(|e| e.to_string())?;
        let features = [&options.patch_features, &options.features]
            .into_iter()
            .flatten()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(",");
        let mut command = Command::new(&options.dx);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // CREATE_NEW_PROCESS_GROUP, as for a natively launched app. Otherwise Ctrl+C in the
            // runner's terminal also reaches dx and the app, and ends an unsaved preview.
            command.creation_flags(0x0000_0200);
        }
        let child = command
            .current_dir(&snapshot.dir)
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
            ])
            .args(
                (!features.is_empty())
                    .then_some(["--features", &features])
                    .iter()
                    .flatten(),
            )
            .arg("--session-cache-dir")
            .arg(options.run_dir.join("patch-cache"))
            .arg(format!("--args={}", args.join(" ")))
            .env("CARGO_BUILD_JOBS", "8")
            .env("CARGO_TARGET_DIR", &workspace.target)
            .stdout(Stdio::from(file.try_clone().map_err(|e| e.to_string())?))
            .stderr(Stdio::from(file))
            .spawn()
            .map_err(|e| format!("Hot-patch tool unavailable: {e}"))?;
        Ok(Self {
            child,
            app: None,
            snapshot,
            log,
            asked: None,
            stopped: false,
        })
    }

    pub fn ready(&mut self, options: &Options, stop: &AtomicBool) -> Result<(), Failure> {
        let mut patience = Patience::new(START_LIMIT);
        loop {
            if stopping(options, stop) {
                return Err(Failure::Stopped);
            }
            if patience.ended(|| owned::compiling(&self.child)) {
                return Err(Failure::Backend("Hot-patch startup did not produce a verified app frame. The app must open the session it is given and capture a frame".into()));
            }
            if self.child.try_wait().map_err(|e| e.to_string())?.is_some() {
                return Err(Failure::Backend(
                    "Hot-patch supervisor exited during startup".into(),
                ));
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
            self.check_log(0)?;
            thread::sleep(Duration::from_millis(100));
        }
    }

    pub fn classify(options: &Options, before: &Sources, after: &Sources) -> Verdict {
        policy::classify(before, after, &options.patch_roots)
    }

    /// Compiles and loads an eligible edit. Returns what it did to the captured pixels.
    pub fn apply(
        &mut self,
        options: &Options,
        changed: Vec<PathBuf>,
        after: &Sources,
        stop: &AtomicBool,
    ) -> Result<String, Failure> {
        let session = options.run_dir.join("session.json");
        let previous = baseline(&session).map_err(|error| {
            if self.app_alive() {
                Failure::Backend(error)
            } else {
                Failure::AppExited
            }
        })?;
        let offset = fs::metadata(&self.log).map_err(|e| e.to_string())?.len() as usize;
        self.asked = Some(offset);
        for path in changed {
            self.snapshot.update(&path, &after[&path])?;
        }
        let mut patience = Patience::new(options.patch_timeout);
        loop {
            if stopping(options, stop) {
                return Err(Failure::Stopped);
            }
            if patience.ended(|| owned::compiling(&self.child)) {
                return Err(Failure::Backend(
                    "Patch was not acknowledged by the app before the timeout".into(),
                ));
            }
            if !self.app_alive() {
                return Err(Failure::AppExited);
            }
            if let Ok(response) = call(&session, Operation::Inspect, None, BTreeMap::new())
                && let Some(frame) = response.frame
                && frame.pid == previous.pid
                && frame.meta.patch > previous.meta.patch
                && frame.seq > previous.seq
            {
                return Ok(pixels(frame, previous));
            }
            self.check_log(offset)?;
            if self.child.try_wait().map_err(|e| e.to_string())?.is_some() {
                return Err(Failure::Backend("Patch supervisor exited".into()));
            }
            thread::sleep(Duration::from_millis(100));
        }
    }

    fn log_since(&self, offset: usize) -> String {
        let bytes = fs::read(&self.log).unwrap_or_default();
        String::from_utf8_lossy(bytes.get(offset..).unwrap_or_default()).into_owned()
    }

    fn check_log(&self, offset: usize) -> Result<(), Failure> {
        match dx_log::failure(&self.log_since(offset)) {
            None => Ok(()),
            Some(Failed::Build) => Err(Failure::Compile),
            Some(Failed::Other) => Err(Failure::Backend(
                "dx could not load or open its build; see hotpatch.log".into(),
            )),
        }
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
            let ended = self
                .asked
                .is_none_or(|at| dx_log::ended(&self.log_since(at)));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compiling_does_not_use_up_the_time_an_app_has_to_answer() {
        let second = Duration::from_secs(1);
        let ago = |time: Duration| Instant::now().checked_sub(time).unwrap();
        let waited = |since: Duration, looked: Duration| Patience {
            limit: 15 * second,
            since: ago(since),
            looked: ago(looked),
        };
        assert!(!waited(20 * second, 2 * second).ended(|| true));
        assert!(waited(20 * second, 2 * second).ended(|| false));
        assert!(!waited(5 * second, 2 * second).ended(|| false));
        // Not asked again within a second, and a compiler that stopped starts the wait anew.
        assert!(!waited(5 * second, Duration::ZERO).ended(|| panic!("asked too soon")));
        let mut patience = waited(20 * second, 2 * second);
        assert!(!patience.ended(|| true));
        assert!(patience.since.elapsed() < second);
    }
}
