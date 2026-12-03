//! Portable development orchestration. All children run directly, without a shell.
mod options;
mod process;
mod watch;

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

fn drive(preview: &mut Preview, stop: &AtomicBool) -> Result<(), String> {
    // Snapshot before building: saves during a build must trigger another build.
    let mut previous = watch::snapshot(&preview.options.watch)?;
    if !preview.build()? {
        return Err("Initial build failed; see build.log in the run directory".into());
    }
    preview.replace()?;
    let mut pending = false;
    while !stop.load(Ordering::Relaxed) && !preview.options.run_dir.join("stop").exists() {
        thread::sleep(Duration::from_millis(300));
        preview.check_child()?;
        let current = watch::snapshot(&preview.options.watch)?;
        if current != previous {
            // Wait for an ordinary editor's burst of writes to settle.
            thread::sleep(Duration::from_millis(300));
            previous = watch::snapshot(&preview.options.watch)?;
            pending = preview.build()?;
        }
        if pending && preview.replace()? {
            pending = false;
        }
    }
    Ok(())
}
