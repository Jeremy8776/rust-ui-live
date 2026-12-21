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

/// A path as people and editors write it, without the `\\?\` prefix that Windows adds to
/// canonical paths.
pub fn shown(path: &Path) -> String {
    let text = path.display().to_string();
    match text.strip_prefix(r"\\?\") {
        Some(plain) if !plain.starts_with("UNC") => plain.to_owned(),
        _ => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_drive_path_loses_its_verbatim_prefix() {
        assert_eq!(shown(Path::new(r"\\?\E:\app\ui.rs")), r"E:\app\ui.rs");
        assert_eq!(shown(Path::new(r"\\?\UNC\host\ui")), r"\\?\UNC\host\ui");
        assert_eq!(shown(Path::new("/app/ui.rs")), "/app/ui.rs");
    }
}
