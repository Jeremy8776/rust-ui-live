//! The patch session across one run: start, apply, pause for a rebuild, resume, disable.
//!
//! Three outcomes stop an edit from being patched, and they are not the same:
//! - invalid Rust (a half-finished save): keep the session, wait for the next save;
//! - a valid edit that cannot be patched: pause, rebuild, start a new session;
//! - a failure of the backend itself: disable patching for the run.
//!
//! A session owns a compiler tree. Its builds are always ended before the caller runs Cargo.
//! dx itself is then left idle until its app has closed: it holds the other end of the app's
//! stdout and stderr, so stopping it makes the app's next `println!` panic.
use super::{
    event,
    hotpatch::HotSession,
    policy::{Sources, Verdict},
    process::Preview,
};
use std::{
    sync::atomic::AtomicBool,
    thread,
    time::{Duration, Instant},
};

pub struct Patching {
    session: Option<HotSession>,
    /// The session no longer patches. It only keeps its app's output open.
    idle: bool,
    wanted: bool,
}

/// What the runner does after a save.
pub enum Next {
    /// The app runs the saved code.
    Applied,
    /// Keep the app, the session and the last accepted sources.
    Wait,
    Rebuild,
}

impl Patching {
    pub fn new(wanted: bool) -> Self {
        Self {
            session: None,
            idle: false,
            wanted,
        }
    }

    /// Patching is enabled for this run and no session is patching.
    pub fn should_start(&self) -> bool {
        self.wanted && (self.session.is_none() || self.idle)
    }

    /// Starts a session, which builds and launches the app itself. No app may be running.
    /// On `false`, patching is disabled and the caller uses the rebuild path.
    pub fn start(
        &mut self,
        preview: &mut Preview,
        sources: &Sources,
        stop: &AtomicBool,
    ) -> Result<bool, String> {
        self.detach()?;
        event(
            preview,
            "hotpatch",
            "trying",
            "Starting the opt-in managed adapter; only eligible source changes reach its compiler snapshot",
        )?;
        let mut session = match HotSession::launch(&preview.options, sources) {
            Ok(session) => session,
            Err(error) => {
                self.wanted = false;
                event(preview, "hotpatch", "unsupported", &error)?;
                return Ok(false);
            }
        };
        let ready = session.ready(&preview.options, stop);
        if let Some(app) = session.app {
            preview.attach(app)?;
        }
        self.session = Some(session);
        if let Err(error) = ready {
            self.disable(preview, &error)?;
            return Ok(false);
        }
        event(
            preview,
            "hotpatch",
            "ready",
            "Verified a captured frame from the owned app",
        )?;
        boundaries(preview)?;
        Ok(true)
    }

    pub fn update(
        &mut self,
        preview: &Preview,
        before: &Sources,
        after: &Sources,
        stop: &AtomicBool,
    ) -> Result<Next, String> {
        let Some(session) = self.session.as_mut().filter(|_| !self.idle) else {
            return Ok(Next::Rebuild);
        };
        match HotSession::classify(&preview.options, before, after) {
            Verdict::Invalid(reason) => {
                event(
                    preview,
                    "hotpatch",
                    "waiting",
                    &format!("Not valid Rust yet, so nothing was compiled; save again. {reason}"),
                )?;
                Ok(Next::Wait)
            }
            Verdict::Ineligible(reason) => {
                event(
                    preview,
                    "hotpatch",
                    "paused",
                    &format!("This edit needs a restart; patching resumes after it. {reason}"),
                )?;
                self.pause(preview)?;
                Ok(Next::Rebuild)
            }
            Verdict::Unchanged => {
                event(
                    preview,
                    "hotpatch",
                    "unchanged",
                    "Only comments or spacing changed, so there is nothing to compile",
                )?;
                Ok(Next::Applied)
            }
            Verdict::Patch(changed) => {
                match session.apply(&preview.options, changed, after, stop) {
                    Ok(pixels) => {
                        event(
                            preview,
                            "hotpatch",
                            "applied",
                            &format!("The running process acknowledged the patch. {pixels}"),
                        )?;
                        Ok(Next::Applied)
                    }
                    Err(error) => {
                        self.disable(preview, &error)?;
                        Ok(Next::Rebuild)
                    }
                }
            }
        }
    }

    /// Stops patching for the rest of the run.
    pub fn disable(&mut self, preview: &Preview, reason: &str) -> Result<(), String> {
        self.wanted = false;
        event(preview, "hotpatch", "fallback", reason)?;
        self.pause(preview)
    }

    /// Ends all patch builds, so that Cargo can run. dx stays while its app does.
    pub fn pause(&mut self, preview: &Preview) -> Result<(), String> {
        let Some(session) = self.session.as_mut().filter(|_| !self.idle) else {
            return Ok(());
        };
        self.idle = session.idle()?;
        if self.idle {
            return Ok(());
        }
        if session.app_alive() {
            event(
                preview,
                "hotpatch",
                "stopped",
                "The patch compiler did not become idle, so it was stopped. The app's output is closed, and the app may exit if it prints",
            )?;
        }
        self.detach()
    }

    pub fn has_session(&self) -> bool {
        self.session.is_some()
    }

    /// Whether stopping dx now would close the output of an app that still runs.
    pub fn holds_output(&self) -> bool {
        self.idle && self.session.as_ref().is_some_and(HotSession::app_alive)
    }

    /// Stops an idle dx once its app has closed. Call it on every tick.
    pub fn release(&mut self) -> Result<(), String> {
        if self.idle && !self.holds_output() {
            return self.detach();
        }
        Ok(())
    }

    /// Stops dx and its builds. Close the app first: see the module comment.
    pub fn detach(&mut self) -> Result<(), String> {
        self.idle = false;
        match self.session.take() {
            Some(mut session) => session.detach(),
            None => Ok(()),
        }
    }
}

/// Session-start check: say now which boundaries dx cannot patch, before an edit under one
/// silently changes nothing. A host without a boundary report is not an error.
fn boundaries(preview: &Preview) -> Result<(), String> {
    let path = preview.options.run_dir.join("boundaries.json");
    // The app has drawn a frame, so a host that reports has reached its first boundary. Do not
    // hold up the first save for one that does not.
    let drawn = Instant::now();
    while !path.exists() {
        if drawn.elapsed() >= Duration::from_millis(500) {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(50));
    }
    let Ok(report) = crate::boundaries::wait(&path, Duration::from_secs(5)) else {
        return Ok(());
    };
    let unpatchable = report.unpatchable();
    if unpatchable.is_empty() {
        return event(preview, "boundaries", "checked", &report.text());
    }
    event(
        preview,
        "boundaries",
        "warning",
        &format!(
            "Cannot be hot-patched (no stable public symbol), edits under them need a restart: {}",
            unpatchable.join(", ")
        ),
    )
}
