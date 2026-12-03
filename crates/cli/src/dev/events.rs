//! Inspectable update decisions, without session credentials or source contents.
use std::{fs::OpenOptions, io::Write, path::Path};
pub fn record(run: &Path, step: &str, outcome: &str, reason: &str) -> Result<(), String> {
    println!("[{step}: {outcome}] {reason}");
    let value = serde_json::json!({"step":step,"outcome":outcome,"reason":reason});
    let mut log = OpenOptions::new()
        .create(true)
        .append(true)
        .open(run.join("updates.jsonl"))
        .map_err(|e| e.to_string())?;
    writeln!(log, "{value}").map_err(|e| e.to_string())
}
