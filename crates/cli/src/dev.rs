//! Ordered updates: host data reload, acknowledged code patch, rebuild/restart, recovery.
mod diagnostics;
mod events;
mod hotpatch;
mod lock;
mod options;
mod owned;
mod patching;
mod policy;
mod process;
mod watch;

use options::Options;
use patching::{Next, Patching};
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
    let mut patching = Patching::new(preview.options.hotpatch);
    let result = drive(&mut preview, &mut patching, &stop);
    if let Err(error) = &result {
        // Say it now: ending the patch session can wait for an unsaved preview.
        let _ = event(&preview, "stop", "failed", error);
    }
    let finished = finish(&mut preview, &mut patching, &stop);
    preview.shutdown();
    result.and(finished)
}

/// Ends the patch session without losing an unsaved preview. dx holds that app's output, so
/// the runner stays until the preview is saved or reverted, unless it is stopped again.
fn finish(preview: &mut Preview, patching: &mut Patching, stop: &AtomicBool) -> Result<(), String> {
    patching.pause(preview)?;
    stop.store(false, Ordering::Relaxed);
    let mut told = false;
    while patching.holds_output() && !stop.load(Ordering::Relaxed) {
        let reason = match preview.close() {
            Ok(true) => break,
            Ok(false) => "It has an unsaved preview".to_owned(),
            Err(error) => error,
        };
        if !std::mem::replace(&mut told, true) {
            event(
                preview,
                "stop",
                "waiting",
                &format!(
                    "The app is still open. {reason}. The runner stops when the app can close: save or revert the preview. Ctrl+C again stops the runner now, but then the app may exit if it prints"
                ),
            )?;
        }
        thread::sleep(Duration::from_millis(300));
    }
    patching.detach()
}

fn event(preview: &Preview, step: &str, outcome: &str, reason: &str) -> Result<(), String> {
    events::record(&preview.options.run_dir, step, outcome, reason)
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

fn stopping(preview: &Preview, stop: &AtomicBool) -> bool {
    stop.load(Ordering::Relaxed) || preview.options.run_dir.join("stop").exists()
}

/// Moves to the version just built. `false` while an unsaved preview defers the restart;
/// otherwise the move is finished, by success or by recovery. With patching enabled, a new
/// patch session launches the app itself; if it cannot start, the built executable is used.
fn restart(
    preview: &mut Preview,
    patching: &mut Patching,
    sources: &policy::Sources,
    stop: &AtomicBool,
    recovered_crash: &mut bool,
) -> Result<bool, String> {
    let applied = if patching.should_start() {
        match preview.close() {
            Ok(true) => {
                if patching.start(preview, sources, stop)? || stopping(preview, stop) {
                    return Ok(true);
                }
                preview.replace()
            }
            other => other,
        }
    } else {
        preview.replace()
    };
    applied.or_else(|error| {
        event(preview, "restart", "failed", &error)?;
        recover(preview)?;
        *recovered_crash = true;
        Ok(true)
    })
}

fn drive(preview: &mut Preview, patching: &mut Patching, stop: &AtomicBool) -> Result<(), String> {
    let mut previous = watch::snapshot(&preview.options.watch)?;
    let mut sources = policy::read(previous.keys().cloned())?;
    event(
        preview,
        "data",
        "available",
        "Registered presentation files reload through the host without compiling Rust",
    )?;
    let mut patched = false;
    if patching.should_start() {
        patched = patching.start(preview, &sources, stop)?;
    } else {
        event(
            preview,
            "hotpatch",
            "skipped",
            "Experimental code patching is disabled; using rebuild/restart",
        )?;
    }
    if stopping(preview, stop) {
        return Ok(());
    }
    // A finished build that no running app shows yet.
    let mut pending = !patched && build(preview)?;
    let mut recovered_crash = false;
    let mut watch_failed = false;
    loop {
        if stopping(preview, stop) {
            break;
        }
        if pending {
            pending = !restart(preview, patching, &sources, stop, &mut recovered_crash)?;
        }
        patching.release()?;
        thread::sleep(Duration::from_millis(300));
        if preview.has_app() && !preview.running()? {
            patching.disable(preview, "The app exited; patching is disabled for this run")?;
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
                if !pending {
                    // The recovered executable predates any patches, so even a save that only
                    // returns to the last patched source must count as a change.
                    sources.clear();
                }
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
        let next_step = patching.update(preview, &sources, &next, stop)?;
        if matches!(next_step, Next::Wait) {
            // `sources` stays at what the app runs, so the corrected save is compared with that.
            continue;
        }
        sources = next;
        if matches!(next_step, Next::Rebuild) && !stopping(preview, stop) {
            pending = build(preview)?;
        }
    }
    Ok(())
}
