//! Ordered updates: host data reload, acknowledged code patch, rebuild/restart, recovery.
mod diagnostics;
mod dx_log;
mod events;
mod exit;
mod finish;
mod hotpatch;
mod lock;
mod options;
mod owned;
mod patching;
mod policy;
mod process;
mod snapshot;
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
    let finished = finish::finish(&mut preview, &mut patching, &stop);
    if let Err(error) = &finished {
        // Only the first error is returned, but a compiler left running must not go unsaid.
        let _ = event(&preview, "stop", "failed", error);
    }
    preview.shutdown();
    result.and(finished)
}

fn event(preview: &Preview, step: &str, outcome: &str, reason: &str) -> Result<(), String> {
    events::record(&preview.options.run_dir, step, outcome, reason)
}

/// Whether the user closed the app that ran last. Then the run ends instead of opening the
/// window again. A crash, a failed start and the runner's own closes do not count.
fn closed(preview: &mut Preview) -> bool {
    let log = preview.options.run_dir.join("hotpatch.log");
    preview.closed_by_user(|| dx_log::app_succeeded(&log))
}

/// Whether a watched file no longer has the content in `sources`. `None` if a file could not be
/// read, as can happen while an editor replaces it.
fn changed(preview: &Preview, sources: &policy::Sources) -> Option<bool> {
    watch::snapshot(&preview.options.watch)
        .and_then(|stamp| policy::read(stamp.keys().cloned()))
        .ok()
        .map(|now| !policy::changes(sources, &now).is_empty())
}

/// Builds with Cargo. `true` if there is a new version to show.
fn build(
    preview: &mut Preview,
    patching: &mut Patching,
    sources: &policy::Sources,
    stop: &AtomicBool,
) -> Result<bool, String> {
    event(
        preview,
        "build",
        "trying",
        "Building the affected package with one Cargo process and eight jobs",
    )?;
    let result = preview.build();
    let built = matches!(result, Ok(true));
    if !built {
        let reason = result.err().unwrap_or_else(|| {
            "Build failed; previous preview kept. See build.log; fix the source and save again"
                .into()
        });
        event(preview, "build", "failed", &reason)?;
    }
    if stopping(&preview.options, stop) {
        // Ctrl+C also ends Cargo, so this result says nothing about the code.
        return Ok(built);
    }
    let current = patching.judge(preview, sources, built)?;
    if !built && !preview.running()? {
        recover(preview)?;
    }
    Ok(built && current)
}

/// Opens the last verified version, unless the app is gone because the user closed it.
fn recover(preview: &mut Preview) -> Result<(), String> {
    if let Err(error) = preview.running() {
        return event(preview, "recovery", "waiting", &error);
    }
    if closed(preview) {
        return Ok(());
    }
    match preview.recover() {
        Ok(true) => {
            preview.confirm();
            Ok(())
        }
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

fn stopping(options: &Options, stop: &AtomicBool) -> bool {
    stop.load(Ordering::Relaxed) || options.run_dir.join("stop").exists()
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
                if patching.start(preview, sources, stop)? || stopping(&preview.options, stop) {
                    return Ok(true);
                }
                // Cargo has just built this code.
                patching.judge(preview, sources, true)?;
                preview.replace()
            }
            other => other,
        }
    } else {
        preview.replace()
    };
    match applied {
        Ok(applied) => {
            if applied {
                preview.confirm();
            }
            Ok(applied)
        }
        Err(error) => {
            event(preview, "restart", "failed", &error)?;
            recover(preview)?;
            *recovered_crash = true;
            Ok(true)
        }
    }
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
    if stopping(&preview.options, stop) {
        return Ok(());
    }
    // A finished build that no running app shows yet.
    let mut pending = !patched && build(preview, patching, &sources, stop)?;
    let mut recovered_crash = false;
    let mut watch_failed = false;
    loop {
        if stopping(&preview.options, stop) {
            break;
        }
        if pending {
            // The app may have ended while Cargo ran. After a crash the restart opens the new
            // version; after a normal close nothing may open.
            preview.running()?;
        }
        if closed(preview) {
            event(
                preview,
                "app",
                "closed",
                "The app was closed normally, so the runner stops",
            )?;
            break;
        }
        if pending {
            pending = !restart(preview, patching, &sources, stop, &mut recovered_crash)?;
        }
        thread::sleep(Duration::from_millis(300));
        if preview.has_app() && !preview.running()? {
            if closed(preview) {
                continue;
            }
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
                pending = build(preview, patching, &sources, stop)?;
                if !pending {
                    // The recovered executable predates any patches, so even a save that only
                    // returns to the last patched source must count as a change.
                    sources.clear();
                }
            }
        }
        // After the check above: an idle dx still has to log how its app exited.
        patching.release()?;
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
        if matches!(next_step, Next::Rebuild) && !stopping(&preview.options, stop) {
            preview.running()?;
            if !closed(preview) {
                pending = build(preview, patching, &sources, stop)?;
            }
        }
    }
    Ok(())
}
