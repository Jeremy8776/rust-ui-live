//! `frame`: return the running app's next captured frame with a diff against the one before.
//!
//! Hosts capture after startup, accepted presentation changes and applied code patches, and
//! on request. The command reads the PNGs the app stored beside its session manifest.
use rust_ui_live_core::{
    FrameInfo, Operation, call,
    frame::{diff, diff_image, read_png, write_png},
};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

pub const HELP: &str = "rust-ui-live frame --session PATH [--capture] [--after SEQ] [--timeout-ms N]\n\nWaits for a frame newer than SEQ (with --capture: newer than the request), then prints its\npath and a pixel diff against the previous frame. A magenta-on-grey diff image is written\nbeside it as frame-NNNNN.diff.png. Without --capture or --after, returns the latest frame.";

pub fn run(mut args: impl Iterator<Item = String>) -> Result<(), String> {
    let (mut session, mut capture, mut after, mut timeout) = (None, false, None, 10_000u64);
    while let Some(flag) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{flag} needs a value"));
        match flag.as_str() {
            "--help" | "-h" => {
                println!("{HELP}");
                return Ok(());
            }
            "--capture" => capture = true,
            "--session" => session = Some(PathBuf::from(value()?)),
            "--after" => after = Some(value()?.parse::<u64>().map_err(|e| e.to_string())?),
            "--timeout-ms" => timeout = value()?.parse::<u64>().map_err(|e| e.to_string())?,
            _ => return Err(format!("Unknown option '{flag}'; use frame --help")),
        }
    }
    let session = session.ok_or("--session is required")?;
    let started = Instant::now();
    if capture {
        let response = call(&session, Operation::Capture, None, BTreeMap::new())?;
        if !response.ok {
            return Err(response.error.unwrap_or_else(|| "Capture refused".into()));
        }
        after = after.or(Some(response.frame.map_or(0, |f| f.seq)));
    }
    let info = wait(&session, after, Duration::from_millis(timeout))?;
    let report = compare(&info)?;
    let output = serde_json::json!({
        "frame": info,
        "diff": report.0,
        "diff_path": report.1,
        "waited_ms": started.elapsed().as_millis(),
    });
    println!(
        "{}",
        serde_json::to_string_pretty(&output).map_err(|e| e.to_string())?
    );
    Ok(())
}

pub fn wait(session: &Path, after: Option<u64>, timeout: Duration) -> Result<FrameInfo, String> {
    let deadline = Instant::now() + timeout;
    loop {
        let response = call(session, Operation::Inspect, None, BTreeMap::new())?;
        if let Some(frame) = response.frame
            && after.is_none_or(|seq| frame.seq > seq)
        {
            return Ok(frame);
        }
        if Instant::now() >= deadline {
            return Err("No new frame before the timeout; does this host capture frames?".into());
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

type Report = (Option<rust_ui_live_core::FrameDiff>, Option<PathBuf>);

/// Diff against the previous stored frame, if it is still on disk.
pub fn compare(info: &FrameInfo) -> Result<Report, String> {
    let Some(previous) = info.previous.as_ref().filter(|p| p.exists()) else {
        return Ok((None, None));
    };
    let (before, after) = (read_png(previous)?, read_png(&info.path)?);
    let summary = diff(&before, &after);
    let mut image_path = None;
    if summary.changed_pixels > 0
        && let Some(image) = diff_image(&before, &after)
    {
        let path = info.path.with_extension("diff.png");
        write_png(&path, &image)?;
        image_path = Some(path);
    }
    Ok((Some(summary), image_path))
}
