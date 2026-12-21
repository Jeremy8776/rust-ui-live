//! Picks the compiler errors out of a Cargo log, for the terminal.
//!
//! The log mixes Cargo's JSON messages, its progress lines and rendered diagnostics. A
//! diagnostic starts at column 0 with `error` or `warning` and runs until the next one.

/// Enough for a page of errors. The log keeps the rest.
const MAX_LINES: usize = 120;

/// The rendered errors, without warnings, progress or JSON. If the log has no recognised
/// error, its last lines, so a failure is never silent.
pub fn errors(log: &str) -> String {
    let lines: Vec<&str> = log
        .lines()
        .filter(|line| !line.starts_with('{') && !is_progress(line))
        .collect();
    let mut in_error = false;
    let mut kept: Vec<&str> = lines
        .iter()
        .copied()
        .filter(|line| {
            if starts(line, "error") {
                in_error = true;
            } else if starts(line, "warning") {
                in_error = false;
            }
            in_error
        })
        .collect();
    if kept.is_empty() {
        kept = lines[lines.len().saturating_sub(20)..].to_vec();
    }
    let hidden = kept.len().saturating_sub(MAX_LINES);
    kept.truncate(MAX_LINES);
    let mut text = kept.join("\n").trim().to_owned();
    if hidden > 0 {
        text.push_str(&format!("\n... {hidden} more lines in the build log"));
    }
    text
}

/// `error: ...` or `error[E0425]: ...`.
fn starts(line: &str, level: &str) -> bool {
    line.strip_prefix(level)
        .is_some_and(|rest| rest.starts_with([':', '[']))
}

/// Cargo's status lines: a capitalised verb right-aligned to column 12, as in `   Compiling x`.
fn is_progress(line: &str) -> bool {
    line.split_at_checked(12).is_some_and(|(verb, rest)| {
        let verb = verb.trim_start();
        rest.starts_with(' ')
            && verb.starts_with(|c: char| c.is_ascii_uppercase())
            && verb.chars().all(|c| c.is_ascii_alphabetic())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_are_shown_without_warnings_progress_or_json() {
        let log = r#"   Compiling ui v0.1.0 (E:\ui)
{"reason":"compiler-artifact","target":{"name":"serde"}}
warning: unused variable: `a`
 --> src/lib.rs:1:5

error[E0425]: cannot find value `missing` in this scope
  --> src/live.rs:12:18
   |
12 |         ui.small(missing);
   |                  ^^^^^^^ not found in this scope

{"reason":"build-finished","success":false}
warning: `ui` (lib) generated 1 warning
error: could not compile `ui` (lib) due to 1 previous error; 1 warning emitted
"#;
        assert_eq!(
            errors(log),
            "error[E0425]: cannot find value `missing` in this scope
  --> src/live.rs:12:18
   |
12 |         ui.small(missing);
   |                  ^^^^^^^ not found in this scope

error: could not compile `ui` (lib) due to 1 previous error; 1 warning emitted"
        );
    }

    #[test]
    fn an_unrecognised_failure_and_a_very_long_one_still_say_something() {
        assert_eq!(errors("   Compiling ui v0.1.0\nkilled\n"), "killed");
        let long = "error: x\n".repeat(MAX_LINES + 3);
        assert!(errors(&long).ends_with("... 3 more lines in the build log"));
        assert_eq!(errors(""), "");
    }
}
