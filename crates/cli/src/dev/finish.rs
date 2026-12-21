//! Ending a patch session without losing an unsaved preview.
//!
//! dx holds the output of the app it started, so the runner stays until that app can close.
//! The wait always has an end: the app closes, the user stops the runner again, or the app
//! repeatedly fails to answer.
use super::{events, patching::Patching, process::Preview};
use std::{
    fs,
    io::ErrorKind,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::Duration,
};

/// Failed attempts to close the app, in a row, before the runner stops anyway.
const ATTEMPTS: u32 = 10;

pub fn finish(
    preview: &mut Preview,
    patching: &mut Patching,
    stop: &AtomicBool,
) -> Result<(), String> {
    if !patching.has_session() {
        return Ok(());
    }
    // Consume this stop request before the pause, which can take seconds, so that a second
    // request made at any time from here is seen.
    stop.store(false, Ordering::Relaxed);
    let run = preview.options.run_dir.clone();
    let file = run.join("stop");
    // A file that cannot be removed is still the first request. Counting it as the second would
    // end the wait at once and lose the preview; Ctrl+C can still force the exit.
    let consumed = match fs::remove_file(&file) {
        Ok(()) => true,
        Err(error) => error.kind() == ErrorKind::NotFound,
    };
    patching.pause(preview)?;
    if patching.holds_output() {
        preview.stopping();
        wait(
            || patching.holds_output(),
            || stop.load(Ordering::Relaxed) || (consumed && file.exists()),
            || preview.close(),
            |outcome, reason| events::record(&run, "stop", outcome, reason),
            Duration::from_millis(300),
        )?;
    }
    patching.detach()
}

fn wait(
    open: impl Fn() -> bool,
    again: impl Fn() -> bool,
    mut close: impl FnMut() -> Result<bool, String>,
    report: impl Fn(&str, &str) -> Result<(), String>,
    tick: Duration,
) -> Result<(), String> {
    let mut told = false;
    let mut failures = 0;
    while open() && !again() {
        match close() {
            Ok(true) => return Ok(()),
            Ok(false) => {
                failures = 0;
                if !std::mem::replace(&mut told, true) {
                    report(
                        "waiting",
                        "The app has an unsaved preview. Save or revert it, and the runner closes the app and stops. Ctrl+C again, or a new `stop` file, stops the runner now, but then the app may exit if it prints",
                    )?;
                }
            }
            Err(error) => {
                failures += 1;
                if failures == ATTEMPTS {
                    return report(
                        "gave-up",
                        &format!(
                            "The app could not be closed, so the runner stops without it. {error}"
                        ),
                    );
                }
            }
        }
        thread::sleep(tick);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    /// Runs the wait against scripted answers from the app; the last answer repeats.
    /// Returns how often the app was asked to close, and what was reported.
    fn run(
        answers: &[Result<bool, &str>],
        open: impl Fn(usize) -> bool,
        again: impl Fn(usize) -> bool,
    ) -> (usize, Vec<String>) {
        let asked = Cell::new(0);
        let reports = RefCell::new(vec![]);
        wait(
            || open(asked.get()),
            || again(asked.get()),
            || {
                let answer = answers[asked.get().min(answers.len() - 1)];
                asked.set(asked.get() + 1);
                answer.map_err(str::to_owned)
            },
            |outcome, _| {
                reports.borrow_mut().push(outcome.to_owned());
                Ok(())
            },
            Duration::ZERO,
        )
        .unwrap();
        (asked.get(), reports.into_inner())
    }

    #[test]
    fn an_unsaved_preview_is_waited_for_and_reported_once() {
        let answers = [Ok(false), Ok(false), Err("busy"), Ok(false), Ok(true)];
        let result = run(&answers, |_| true, |_| false);
        assert_eq!(result, (5, vec!["waiting".to_owned()]));
        assert_eq!(run(&[Ok(true)], |_| true, |_| false), (1, vec![]));
    }

    #[test]
    fn a_second_stop_or_the_app_closing_ends_the_wait() {
        assert_eq!(run(&[Ok(false)], |_| true, |asked| asked == 3).0, 3);
        assert_eq!(run(&[Ok(false)], |asked| asked < 2, |_| false).0, 2);
        assert_eq!(run(&[Ok(false)], |_| true, |_| true).0, 0);
    }

    #[test]
    fn an_app_that_never_answers_does_not_hold_the_runner_for_ever() {
        let (asked, reports) = run(&[Err("no answer")], |_| true, |_| false);
        assert_eq!(asked, ATTEMPTS as usize);
        assert_eq!(reports, ["gave-up"]);
    }
}
