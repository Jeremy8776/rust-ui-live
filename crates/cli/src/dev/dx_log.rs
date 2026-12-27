//! What dx 0.7 says about itself in `hotpatch.log`.
//!
//! The log also holds the app's own output, one line per message with the same `12.34s ERROR `
//! prefix, and compiler output quoted by dx. So only dx's own messages count, and only directly
//! after that prefix.
use std::{
    fs,
    path::Path,
    thread,
    time::{Duration, Instant},
};

/// How long dx has to log that its app exited, once the app is gone.
const EXIT_WAIT: Duration = Duration::from_secs(1);

/// The first failure dx reported.
#[derive(Debug, PartialEq)]
pub enum Failed {
    /// The build itself. The code may be wrong, or the way dx builds it.
    Build,
    /// Loading a finished build into the app, or opening it. The code did compile.
    Other,
}

pub fn failure(log: &str) -> Option<Failed> {
    log.lines().find_map(|line| {
        let line = plain(line);
        let text = message(&line, " ERROR ")?;
        if text.starts_with("Build failed: ") {
            Some(Failed::Build)
        } else if text.starts_with("Failed to hot-patch app: ")
            || text.starts_with("Failed to open app: ")
        {
            Some(Failed::Other)
        } else {
            None
        }
    })
}

/// Whether the last build that dx reported on has ended, well or badly. After some patch
/// failures dx starts a full rebuild by itself, which is a new build.
pub fn ended(log: &str) -> bool {
    let mut ended = false;
    for line in log.lines() {
        let line = plain(line);
        if let Some(text) = message(&line, " ERROR ") {
            ended |=
                text.starts_with("Build failed: ") || text.starts_with("Failed to hot-patch app: ");
        } else if let Some(text) = message(&line, "  INFO ") {
            ended |= text.starts_with("Hot-patching: ") && text.contains(" took ");
            ended &= !text.starts_with("Starting full rebuild: ");
        }
    }
    ended
}

/// Whether dx saw its app, which has just gone, exit with success. dx is the app's parent, so
/// only dx has the exit status. `false` if dx says nothing in time.
pub fn app_succeeded(path: &Path) -> bool {
    let deadline = Instant::now() + EXIT_WAIT;
    loop {
        let log = fs::read(path).unwrap_or_default();
        if let Some(success) = app_exit(&String::from_utf8_lossy(&log)) {
            return success;
        }
        if Instant::now() >= deadline {
            return false;
        }
        thread::sleep(Duration::from_millis(50));
    }
}

/// How the last app exit that dx logged went. dx logs none for an app it closes itself.
fn app_exit(log: &str) -> Option<bool> {
    log.lines().rev().find_map(|line| {
        let line = plain(line);
        let (level, success, end) = if line.contains(" ERROR ") {
            (" ERROR ", false, "with error: ")
        } else {
            ("  INFO ", true, "gracefully.")
        };
        let text = message(&line, level)?.strip_prefix("Application [")?;
        let (_, how) = text.split_once("] exited ")?;
        how.starts_with(end).then_some(success)
    })
}

/// The text after dx's `12.34s LEVEL ` prefix, from a line without colours.
fn message<'a>(line: &'a str, level: &str) -> Option<&'a str> {
    let (time, text) = line.trim_start().split_once(level)?;
    time.strip_suffix('s')?.parse::<f64>().ok()?;
    Some(text)
}

/// Removes terminal colour sequences (`ESC [ ... m`).
fn plain(line: &str) -> String {
    let mut parts = line.split("\u{1b}[");
    let mut text = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        text.push_str(part.split_once('m').map_or(part, |(_, rest)| rest));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    // The formats are from dx 0.7.11 logs and source.
    #[test]
    fn only_dx_reporting_its_own_failure_counts_as_a_failed_patch() {
        for build in [
            "  9.37s ERROR \u{1b}[31mBuild failed\u{1b}[0m: Failed to replay workspace crate 'ui'",
            "  8.16s ERROR \u{1b}[31mBuild failed\u{1b}[0m: Cargo build failed - no output location.",
        ] {
            assert_eq!(failure(build), Some(Failed::Build), "{build}");
        }
        for other in [
            "  9.37s ERROR Failed to hot-patch app: no cache",
            "  9.37s ERROR Failed to open app: no executable",
        ] {
            assert_eq!(failure(other), Some(Failed::Other), "{other}");
        }
        for app_output in [
            " 11.75s ERROR error: app stderr",
            " 11.75s  INFO error: app stdout",
            " 11.75s ERROR upload: Build failed: 500 from server",
            " 11.75s  INFO could not compile the shader, using the fallback",
            "Build failed: printed without dx's prefix",
            " 11.75s  INFO Hot-patching: \u{1b}[32mui\\src\\live.rs\u{1b}[0m took 1799ms",
        ] {
            assert_eq!(failure(app_output), None, "{app_output}");
        }
    }

    #[test]
    fn a_rebuild_that_fails_after_a_failed_load_does_not_blame_the_code() {
        let log =
            "  9.37s ERROR Failed to hot-patch app: no cache\n  9.90s ERROR Build failed: x\n";
        assert_eq!(failure(log), Some(Failed::Other));
    }

    #[test]
    fn a_dx_build_has_ended_only_when_dx_says_so_and_started_no_other() {
        let patched =
            " 11.75s  INFO Hot-patching: \u{1b}[32mui\\src\\live.rs\u{1b}[0m took 1799ms\n";
        let failed = "  9.37s ERROR \u{1b}[31mBuild failed\u{1b}[0m: Failed to replay 'ui'\n";
        let rejected = "  9.37s ERROR Failed to hot-patch app: no cache\n";
        let rebuild = "  9.37s  INFO Starting full rebuild: no cache\n";
        let app = " 11.75s  INFO app stdout\n 11.75s ERROR app stderr\n";
        assert!(!ended(""));
        assert!(!ended(app));
        for end in [patched, failed, rejected] {
            assert!(ended(&format!("{app}{end}{app}")), "{end}");
        }
        assert!(!ended(&format!("{rejected}{rebuild}{app}")));
        assert!(ended(&format!("{rejected}{rebuild}{app}{failed}")));
    }

    #[test]
    fn an_app_closed_well_only_if_dx_itself_says_it_exited_gracefully() {
        let well = " 20.10s  INFO Application [windows] exited gracefully.\n               \u{2022} To restart the app, press `r`\n";
        let badly = " 20.10s ERROR Application [windows] exited with error: exit code: 101\n";
        let app = " 20.05s  INFO saved\n 20.06s ERROR warning on exit\n";
        assert_eq!(app_exit(&format!("{app}{well}")), Some(true));
        assert_eq!(app_exit(&format!("{app}{badly}{app}")), Some(false));
        for silent in [
            app,
            "",
            " 20.10s  INFO worker: Application [windows] exited gracefully.\n",
            "Application [windows] exited gracefully.\n",
            " 20.10s ERROR Application [windows] exited gracefully.\n",
        ] {
            assert_eq!(app_exit(silent), None, "{silent}");
        }
    }
}
