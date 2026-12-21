//! Ordered updates: host data reload, acknowledged code patch, rebuild/restart, recovery.
mod diagnostics;
mod events;
mod hotpatch;
mod lock;
mod options;
mod owned;
mod policy;
mod process;
mod watch;

use hotpatch::HotSession;
use options::Options;
use process::Preview;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

pub fn run(args: Vec<String>) -> Result<(), String> {
    let Some(options) = Options::parse(args)? else {
        return Ok(());
    };
    let stop = Arc::new(AtomicBool::new(false));
    let requested = Arc::clone(&stop);
    ctrlc::set_handler(move || requested.store(true, Ordering::Relaxed))
        .map_err(|e| e.to_string())?;
    let mut preview = Preview::new(options)?;
    let result = drive(&mut preview, &stop);
    preview.shutdown();
    result
}

fn event(preview: &Preview, step: &str, outcome: &str, reason: &str) -> Result<(), String> {
    events::record(&preview.options.run_dir, step, outcome, reason)
}

fn disable_patch(
    preview: &Preview,
    hot: &mut Option<HotSession>,
    reason: &str,
) -> Result<(), String> {
    event(preview, "hotpatch", "fallback", reason)?;
    if let Some(mut session) = hot.take() {
        session.detach()?;
    }
    Ok(())
}

fn build(preview: &mut Preview) -> Result<bool, String> {
    event(
        preview,
        "build",
        "trying",
        "Building the affected package with one Cargo process and eight jobs",
    )?;
    match preview.build() {
        Ok(true) => Ok(true),
        result => {
            let reason = result.err().unwrap_or_else(|| "Build failed; previous preview kept. See build.log; fix the source and save again".into());
            event(preview, "build", "failed", &reason)?;
            if !preview.running()? {
                recover(preview)?;
            }
            Ok(false)
        }
    }
}

fn recover(preview: &mut Preview) -> Result<(), String> {
    match preview.recover() {
        Ok(true) => Ok(()),
        result => event(
            preview,
            "recovery",
            "waiting",
            &result.err().unwrap_or_else(|| {
                "No verified executable available; waiting for a corrected save".into()
            }),
        ),
    }
}

/// Reports a failed source read once per run of failures; the loop then retries each tick.
fn watch_retry(preview: &Preview, failed: &mut bool, error: &str) -> Result<(), String> {
    if !std::mem::replace(failed, true) {
        event(
            preview,
            "watch",
            "retrying",
            &format!("Could not read the watched sources ({error}); retrying"),
        )?;
    }
    Ok(())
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

fn drive(preview: &mut Preview, stop: &AtomicBool) -> Result<(), String> {
    let mut previous = watch::snapshot(&preview.options.watch)?;
    let mut sources = policy::read(previous.keys().cloned())?;
    event(
        preview,
        "data",
        "available",
        "Registered presentation files reload through the host without compiling Rust",
    )?;
    let mut hot = None;
    if preview.options.hotpatch {
        event(
            preview,
            "hotpatch",
            "trying",
            "Starting the opt-in managed adapter; only eligible source changes reach its compiler snapshot",
        )?;
        match HotSession::launch(&preview.options, &sources) {
            Ok(mut session) => {
                let ready = session.ready(&preview.options, stop);
                if let Some(app) = session.app {
                    preview.attach(app)?;
                }
                hot = Some(session);
                match ready {
                    Ok(()) => {
                        event(
                            preview,
                            "hotpatch",
                            "ready",
                            "Verified a captured frame from the owned app",
                        )?;
                        boundaries(preview)?;
                    }
                    Err(error) => disable_patch(preview, &mut hot, &error)?,
                }
            }
            Err(error) => event(preview, "hotpatch", "unsupported", &error)?,
        }
    } else {
        event(
            preview,
            "hotpatch",
            "skipped",
            "Experimental code patching is disabled; using rebuild/restart",
        )?;
    }
    if stop.load(Ordering::Relaxed) || preview.options.run_dir.join("stop").exists() {
        return Ok(());
    }
    let mut pending = if hot.is_none() {
        build(preview)?
    } else {
        false
    };
    let mut recovered_crash = false;
    let mut watch_failed = false;
    loop {
        if stop.load(Ordering::Relaxed) || preview.options.run_dir.join("stop").exists() {
            break;
        }
        if pending {
            match preview.replace() {
                Ok(applied) => {
                    pending = !applied;
                }
                Err(error) => {
                    pending = false;
                    event(preview, "restart", "failed", &error)?;
                    recover(preview)?;
                    recovered_crash = true;
                }
            }
        }
        thread::sleep(Duration::from_millis(300));
        if preview.has_app() && !preview.running()? {
            disable_patch(
                preview,
                &mut hot,
                "The app exited; patching is disabled for this run",
            )?;
            if recovered_crash {
                event(
                    preview,
                    "recovery",
                    "waiting",
                    "Recovery app also exited; no automatic restart loop. Fix source and save again",
                )?;
            } else {
                recovered_crash = true;
                pending = build(preview)?;
            }
        }
        let watch_root = &preview.options.watch;
        let current = match watch::snapshot(watch_root) {
            Ok(current) => current,
            Err(error) => {
                watch_retry(preview, &mut watch_failed, &error)?;
                continue;
            }
        };
        if current == previous {
            watch_failed = false;
            continue;
        }
        thread::sleep(Duration::from_millis(300));
        // A file can vanish or be locked between the listing and the read: a branch
        // switch, an editor's replace-on-save, a Windows sharing violation. `previous`
        // stays unchanged on failure, so the next tick sees the difference again.
        let settled = watch::snapshot(watch_root).and_then(|stamp| {
            let next = policy::read(stamp.keys().cloned())?;
            Ok((stamp, next))
        });
        let next = match settled {
            Ok((stamp, next)) => {
                previous = stamp;
                next
            }
            Err(error) => {
                watch_retry(preview, &mut watch_failed, &error)?;
                continue;
            }
        };
        watch_failed = false;
        if policy::changes(&sources, &next).is_empty() {
            continue;
        }
        recovered_crash = false;
        let patched = if let Some(session) = &mut hot {
            match session.update(&preview.options, &sources, &next, stop) {
                Ok(()) => {
                    event(
                        preview,
                        "hotpatch",
                        "applied",
                        "A newer code-patch frame was captured in the same process",
                    )?;
                    true
                }
                Err(error) => {
                    disable_patch(preview, &mut hot, &error)?;
                    false
                }
            }
        } else {
            false
        };
        sources = next;
        if !patched
            && !stop.load(Ordering::Relaxed)
            && !preview.options.run_dir.join("stop").exists()
        {
            pending = build(preview)?;
        }
    }
    // Stop compiler ownership before Preview::shutdown handles dirty/clean app closure.
    if let Some(mut session) = hot {
        session.detach()?;
    }
    Ok(())
}
