//! The patch session across one run: start, apply, pause for a rebuild, resume, disable.
//!
//! Four outcomes stop an edit from being patched, and they are not the same:
//! - invalid Rust (a half-finished save): keep the session, wait for the next save;
//! - a valid edit that cannot be patched: pause, rebuild, start a new session;
//! - an edit that dx cannot compile: pause, and let the normal Cargo build show who was at
//!   fault. If Cargo cannot build it either, a new session starts after the corrected save;
//! - a failure of the backend itself: disable patching for the run.
//!
//! A session owns a compiler tree. Its builds are always ended before the caller runs Cargo.
//! dx itself is then left idle until its app has closed: it holds the other end of the app's
//! stdout and stderr, so stopping it makes the app's next `println!` panic.
use super::{
    changed, closed, event,
    hotpatch::{Failure, HotSession},
    policy::{Sources, Verdict},
    process::Preview,
    stopping,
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
    trust: Trust,
}

/// Whether the patch backend may be used again in this run.
struct Trust {
    wanted: bool,
    /// dx could not compile code that Cargo has not judged yet.
    doubted: bool,
}

#[derive(Debug, PartialEq)]
enum Fault {
    Code,
    Backend,
    /// Nobody's yet: Cargo built a newer save than the one dx could not compile.
    Newer,
    /// Nobody's yet: the sources could not be read, so what Cargo built is not known.
    Unknown,
}

impl Trust {
    fn new(wanted: bool) -> Self {
        Self {
            wanted,
            doubted: false,
        }
    }

    fn doubt(&mut self) {
        self.doubted = self.wanted;
    }

    /// Settles a doubt with Cargo's result. `None` if there was none. `changed` says whether the
    /// sources have moved on since dx read them; only a certain "no" can blame the backend.
    fn judge(&mut self, built: bool, changed: impl FnOnce() -> Option<bool>) -> Option<Fault> {
        if !std::mem::take(&mut self.doubted) {
            return None;
        }
        if !built {
            return Some(Fault::Code);
        }
        Some(match changed() {
            Some(true) => Fault::Newer,
            None => Fault::Unknown,
            Some(false) => {
                self.end();
                Fault::Backend
            }
        })
    }

    fn end(&mut self) {
        *self = Self::new(false);
    }
}

/// What the runner does after a save.
pub enum Next {
    /// The app runs the saved code.
    Applied,
    /// Keep the app, the session and the last accepted sources.
    Wait,
    Rebuild,
    /// The user stopped the runner or closed the app, so there is nothing to build.
    Ended,
}

impl Patching {
    pub fn new(wanted: bool) -> Self {
        Self {
            session: None,
            idle: false,
            trust: Trust::new(wanted),
        }
    }

    /// Patching is enabled for this run and no session is patching.
    pub fn should_start(&self) -> bool {
        self.trust.wanted && (self.session.is_none() || self.idle)
    }

    /// Starts a session, which builds and launches the app itself. No app may be running.
    /// On `false`, the caller uses the rebuild path, unless the runner is stopping.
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
            Err(_) if stopping(&preview.options, stop) => {
                // Ctrl+C also ends the `cargo metadata` that a launch runs.
                self.failed(preview, Failure::Stopped)?;
                return Ok(false);
            }
            Err(error) => {
                self.trust.end();
                event(preview, "hotpatch", "unsupported", &error)?;
                return Ok(false);
            }
        };
        let ready = session.ready(&preview.options, stop);
        if let Some(app) = session.app {
            preview.attach(app)?;
        }
        self.session = Some(session);
        if let Err(failure) = ready {
            self.failed(preview, failure)?;
            return Ok(false);
        }
        preview.confirm();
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
        preview: &mut Preview,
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
                    Err(failure) => self.failed(preview, failure),
                }
            }
        }
    }

    /// Answers a session start or a patch that did not succeed.
    fn failed(&mut self, preview: &mut Preview, failure: Failure) -> Result<Next, String> {
        let reason = match failure {
            Failure::Stopped => {
                event(
                    preview,
                    "stop",
                    "requested",
                    "The runner was stopped before the patch compiler finished; nothing failed",
                )?;
                return Ok(Next::Ended);
            }
            Failure::Compile => {
                event(
                    preview,
                    "hotpatch",
                    "paused",
                    "The patch compiler could not build this code, so a normal Cargo build checks it. See hotpatch.log",
                )?;
                self.trust.doubt();
                self.pause(preview)?;
                return Ok(Next::Rebuild);
            }
            Failure::AppExited => {
                // Before the session ends: dx is still there to say how its app exited.
                preview.running()?;
                if closed(preview) {
                    return Ok(Next::Ended);
                }
                "Preview exited during hot-patching".to_owned()
            }
            Failure::Backend(reason) => reason,
        };
        self.disable(preview, &reason)?;
        Ok(Next::Rebuild)
    }

    /// Settles a failed patch build of `sources` with the result of a Cargo build. Call it after
    /// every Cargo build; it does nothing if the patch compiler had not failed. `false` if
    /// Cargo built a newer save, which the next tick builds again for a new session.
    pub fn judge(
        &mut self,
        preview: &Preview,
        sources: &Sources,
        built: bool,
    ) -> Result<bool, String> {
        match self.trust.judge(built, || changed(preview, sources)) {
            None => {}
            // A quick correction, saved before Cargo read the file, must not blame the backend.
            Some(Fault::Newer) => {
                event(
                    preview,
                    "hotpatch",
                    "waiting",
                    "The source was saved again before Cargo built it, so patching resumes with that save",
                )?;
                return Ok(false);
            }
            // Show Cargo's build. If dx is at fault, the next session fails and is judged again.
            Some(Fault::Unknown) => event(
                preview,
                "hotpatch",
                "waiting",
                "Cargo built the code, but the sources could not be read to compare them, so patching stays enabled",
            )?,
            Some(Fault::Code) => event(
                preview,
                "hotpatch",
                "waiting",
                "Cargo could not build this code either, so patching resumes after a corrected save",
            )?,
            Some(Fault::Backend) => self.disable(
                preview,
                "Cargo built the code that the patch compiler could not; patching is disabled for this run. See hotpatch.log",
            )?,
        }
        Ok(true)
    }

    /// Stops patching for the rest of the run.
    pub fn disable(&mut self, preview: &Preview, reason: &str) -> Result<(), String> {
        self.trust.end();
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

#[cfg(test)]
mod tests {
    use super::*;

    fn same() -> Option<bool> {
        Some(false)
    }

    #[test]
    fn code_that_cargo_rejects_too_keeps_patching_for_the_corrected_save() {
        let mut trust = Trust::new(true);
        trust.doubt();
        assert_eq!(trust.judge(false, same), Some(Fault::Code));
        assert!(trust.wanted);
        // The corrected save builds, and nothing is left to blame on the backend.
        assert_eq!(trust.judge(true, same), None);
        assert!(trust.wanted);
        trust.doubt();
        assert_eq!(trust.judge(false, same), Some(Fault::Code));
        assert!(trust.wanted);
    }

    #[test]
    fn code_that_cargo_builds_ends_patching_for_the_run() {
        let mut trust = Trust::new(true);
        trust.doubt();
        assert_eq!(trust.judge(true, same), Some(Fault::Backend));
        assert!(!trust.wanted);
        assert_eq!(trust.judge(true, same), None);
    }

    #[test]
    fn cargo_settles_only_a_doubt_that_still_stands() {
        let mut trust = Trust::new(true);
        trust.doubt();
        trust.end();
        assert_eq!(trust.judge(false, same), None);
        assert!(!trust.wanted);
        // Neither a newer save nor an unreadable one shows that dx failed on good code.
        for (changed, fault) in [(Some(true), Fault::Newer), (None, Fault::Unknown)] {
            let mut trust = Trust::new(true);
            trust.doubt();
            assert_eq!(trust.judge(true, || changed), Some(fault));
            assert_eq!(trust.judge(true, same), None);
            assert!(trust.wanted);
            // The next session can still show that the backend is at fault.
            trust.doubt();
            assert_eq!(trust.judge(true, same), Some(Fault::Backend));
        }
        // A run without patching never has a backend to doubt.
        let mut off = Trust::new(false);
        off.doubt();
        assert_eq!(off.judge(true, same), None);
        assert!(!off.wanted);
    }
}
