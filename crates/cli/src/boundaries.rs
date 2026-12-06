//! `boundaries`: list the hot-patch boundaries a running app has called, and whether dx can
//! patch each one.
//!
//! The app does the check itself (`rust-ui-live-hot` looks each boundary up among the PDB
//! public symbols of its own executable) and keeps the result in `boundaries.json` beside its
//! session manifest. This command prints that report and fails when a boundary cannot be
//! patched, so a script or a person sees the problem before an edit silently does nothing.
use serde_json::Value;
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

pub const HELP: &str = "rust-ui-live boundaries --session PATH | --report PATH [--timeout-ms N]\n\nPrints each hot-patch boundary the running app has called so far and whether it can be\npatched. A boundary is unpatchable when it has no stable public symbol in the executable's\nPDB (Windows): the patch loads and the screen does not change. Exits with code 1 if any\nboundary is unpatchable. Visit the screens you care about first: a boundary is listed when it\nis first called. --session reads boundaries.json beside the session manifest.";

pub struct Report {
    pub check: String,
    /// Label, status (`patchable`, `unpatchable` or `unchecked`) and detail.
    pub rows: Vec<(String, String, String)>,
}

impl Report {
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let value: Value = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        let text = |value: &Value, key: &str| {
            value
                .get(key)
                .and_then(Value::as_str)
                .map(str::to_owned)
                .ok_or_else(|| format!("Boundary report has no '{key}'"))
        };
        let rows = value
            .get("boundaries")
            .and_then(Value::as_array)
            .ok_or("Boundary report has no 'boundaries'")?
            .iter()
            .map(|row| {
                Ok((
                    text(row, "label")?,
                    text(row, "status")?,
                    text(row, "detail")?,
                ))
            })
            .collect::<Result<_, String>>()?;
        Ok(Self {
            check: text(&value, "check")?,
            rows,
        })
    }

    pub fn unpatchable(&self) -> Vec<&str> {
        self.rows
            .iter()
            .filter(|(_, status, _)| status == "unpatchable")
            .map(|(label, ..)| label.as_str())
            .collect()
    }

    pub fn text(&self) -> String {
        let mut out = String::new();
        for (label, status, detail) in &self.rows {
            out.push_str(&match status.as_str() {
                "unpatchable" => format!("UNPATCHABLE  {label}\n             {detail}\n"),
                "patchable" => format!("patchable    {label}\n"),
                _ => format!("unchecked    {label}\n"),
            });
        }
        let bad = self.unpatchable().len();
        out.push_str(&if self.check != "ready" {
            format!("Not checked ({}).", self.check)
        } else if bad > 0 {
            format!(
                "{bad} of {} boundaries cannot be patched: edits under them need a restart. Declare them with rust_ui_live_hot::boundaries! in a module that is public from the crate root.",
                self.rows.len()
            )
        } else {
            format!("All {} boundaries called so far can be patched.", self.rows.len())
        });
        out
    }
}

/// Reads the report, waiting while the app is still loading its symbols.
pub fn wait(path: &Path, timeout: Duration) -> Result<Report, String> {
    let deadline = Instant::now() + timeout;
    loop {
        let report = std::fs::read(path)
            .map_err(|e| format!("{}: {e}", path.display()))
            .and_then(|bytes| Report::parse(&bytes));
        match report {
            Ok(report) if report.check != "loading" => return Ok(report),
            result if Instant::now() >= deadline => {
                return result.map_err(|error| {
                    format!("{error}. Is the app built with rust-ui-live-hot's `hotpatch` feature, and does it call report_boundaries_to?")
                });
            }
            _ => std::thread::sleep(Duration::from_millis(50)),
        }
    }
}

pub fn run(mut args: impl Iterator<Item = String>) -> Result<(), String> {
    let (mut report, mut timeout) = (None, 5_000u64);
    while let Some(flag) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{flag} needs a value"));
        match flag.as_str() {
            "--help" | "-h" => {
                println!("{HELP}");
                return Ok(());
            }
            "--session" => report = Some(PathBuf::from(value()?).with_file_name("boundaries.json")),
            "--report" => report = Some(PathBuf::from(value()?)),
            "--timeout-ms" => timeout = value()?.parse::<u64>().map_err(|e| e.to_string())?,
            _ => return Err(format!("Unknown option '{flag}'; use boundaries --help")),
        }
    }
    let report = wait(
        &report.ok_or("--session or --report is required")?,
        Duration::from_millis(timeout),
    )?;
    println!("{}", report.text());
    if !report.unpatchable().is_empty() {
        std::process::exit(1);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPORT: &str = r#"{"schema_version":1,"pid":7,"exe":"C:\\demo.exe","check":"ready","boundaries":[
        {"label":"ui::live::page","status":"patchable","detail":"_ZN2ui4live8exported4page17hE"},
        {"label":"ui::footer_body","status":"unpatchable","detail":"it has no public symbol (internal linkage)"}]}"#;

    #[test]
    fn a_private_boundary_is_named_with_its_reason_and_counts_as_a_failure() {
        let report = Report::parse(REPORT.as_bytes()).unwrap();
        assert_eq!(report.unpatchable(), ["ui::footer_body"]);
        let text = report.text();
        assert!(text.contains("patchable    ui::live::page\n"));
        assert!(
            text.contains("UNPATCHABLE  ui::footer_body\n             it has no public symbol")
        );
        assert!(text.ends_with("public from the crate root."));
        assert!(text.contains("1 of 2 boundaries cannot be patched"));
    }

    #[test]
    fn an_unavailable_check_is_reported_as_not_checked_and_never_as_a_pass() {
        let report = Report::parse(
            br#"{"check":"unavailable: no PDB","boundaries":[{"label":"a","status":"unchecked","detail":""}]}"#,
        )
        .unwrap();
        assert!(report.unpatchable().is_empty());
        assert_eq!(
            report.text(),
            "unchecked    a\nNot checked (unavailable: no PDB)."
        );
        assert!(Report::parse(b"{}").is_err());
        assert!(Report::parse(br#"{"check":"ready","boundaries":[{"label":"a"}]}"#).is_err());
    }

    #[test]
    fn waiting_ends_with_a_hint_when_no_report_appears() {
        let missing = std::env::temp_dir().join("rust-ui-live-no-such-boundaries.json");
        let error = wait(&missing, Duration::from_millis(1)).err().unwrap();
        assert!(error.contains("report_boundaries_to"));
    }
}
