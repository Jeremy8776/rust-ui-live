//! The patch session across one run: start, apply, pause for a rebuild, resume, disable.
//!
//! Three outcomes stop an edit from being patched, and they are not the same:
//! - invalid Rust (a half-finished save): keep the session, wait for the next save;
//! - a valid edit that cannot be patched: pause, rebuild, start a new session;
//! - a failure of the backend itself: disable patching for the run.
//!
//! A session owns a compiler tree. It is always stopped before the caller runs Cargo.
use super::{
    event,
    hotpatch::HotSession,
    policy::{Sources, Verdict},
    process::Preview,
};
use std::{sync::atomic::AtomicBool, time::Duration};

pub struct Patching {
    session: Option<HotSession>,
    wanted: bool,
}

/// What the runner does after a save.
pub enum Next {
    Applied,
    /// Keep the app, the session and the last accepted sources.
    Wait,
    Rebuild,
}

impl Patching {
    pub fn new(wanted: bool) -> Self {
        Self {
            session: None,
            wanted,
        }
    }

    /// Patching is enabled for this run and no session is running yet.
    pub fn should_start(&self) -> bool {
        self.wanted && self.session.is_none()
    }

    /// Starts a session, which builds and launches the app itself. No app may be running.
    /// On `false`, patching is disabled and the caller uses the rebuild path.
    pub fn start(
        &mut self,
        preview: &mut Preview,
        sources: &Sources,
        stop: &AtomicBool,
    ) -> Result<bool, String> {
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
        let Some(session) = &mut self.session else {
            return Ok(Next::Rebuild);
        };
        match session.classify(before, after) {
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
                self.detach()?;
                Ok(Next::Rebuild)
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
        self.detach()
    }

    /// Stops the compiler tree and leaves the app running.
    pub fn detach(&mut self) -> Result<(), String> {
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
