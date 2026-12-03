//! Measure source save to captured frame of the running app.
//!
//! Rewrites `Code marker N` in a Rust source file, then waits for the first stored frame that
//! comes from new code: a higher patch count (hot-patch) or a new process (rebuild/restart).
//! The time is `frame.captured_unix_ms - save time`, so it ends when pixels were read back
//! from the painted frame. The pixel diff confirms the change is visible.
//!
//! edit_to_frame --session PATH --source FILE [--runs 5] [--timeout-ms 600000]
use rust_ui_live_core::{FrameInfo, Operation, call, frame::unix_ms};
use std::{collections::BTreeMap, path::PathBuf, thread, time::Duration};

#[path = "../src/frame.rs"]
#[allow(dead_code)]
mod frame_cli;

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(2);
    }
}

fn latest(session: &std::path::Path) -> Option<FrameInfo> {
    call(session, Operation::Inspect, None, BTreeMap::new())
        .ok()?
        .frame
}

fn run() -> Result<(), String> {
    let (mut session, mut source, mut runs, mut timeout) = (None, None, 5u32, 600_000u128);
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        let value = args.next().ok_or_else(|| format!("{flag} needs a value"))?;
        match flag.as_str() {
            "--session" => session = Some(PathBuf::from(value)),
            "--source" => source = Some(PathBuf::from(value)),
            "--runs" => runs = value.parse().map_err(|e| format!("{e}"))?,
            "--timeout-ms" => timeout = value.parse().map_err(|e| format!("{e}"))?,
            _ => return Err(format!("Unknown option '{flag}'")),
        }
    }
    let (session, source) = (session.ok_or("--session")?, source.ok_or("--source")?);
    let mut samples = vec![];
    for run in 1..=runs {
        let base = latest(&session).ok_or("App has no captured frame yet")?;
        let text = std::fs::read_to_string(&source).map_err(|e| e.to_string())?;
        let start = text
            .find("Code marker ")
            .ok_or("No 'Code marker N' in source")?;
        let digits = text[start + 12..]
            .bytes()
            .take_while(u8::is_ascii_digit)
            .count();
        let next: u64 = text[start + 12..start + 12 + digits].parse().unwrap_or(0) + 1;
        let edited = format!(
            "{}{next}{}",
            &text[..start + 12],
            &text[start + 12 + digits..]
        );
        let saved = unix_ms();
        std::fs::write(&source, edited).map_err(|e| e.to_string())?;
        let frame = loop {
            if let Some(f) = latest(&session)
                && f.seq > base.seq
                && (f.meta.patch > base.meta.patch || f.pid != base.pid)
            {
                break f;
            }
            if unix_ms() - saved > timeout {
                return Err(format!("Run {run}: no new-code frame within {timeout} ms"));
            }
            thread::sleep(Duration::from_millis(20));
        };
        let ms = frame.captured_unix_ms.saturating_sub(saved);
        let (diff, _) = frame_cli::compare(&frame)?;
        let changed = diff.map_or(0, |d| d.changed_pixels);
        println!(
            "run {run}: marker {next}, {ms} ms, reason {}, pid {}, patch {}, changed pixels {changed}",
            frame.meta.reason, frame.pid, frame.meta.patch
        );
        samples.push(ms);
        thread::sleep(Duration::from_millis(1500));
    }
    samples.sort_unstable();
    println!(
        "median {} ms, min {} ms, max {} ms over {} runs",
        samples[samples.len() / 2],
        samples[0],
        samples[samples.len() - 1],
        samples.len()
    );
    Ok(())
}
