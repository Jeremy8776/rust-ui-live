use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
};

static NEXT_FILE: AtomicU64 = AtomicU64::new(0);

/// Exact bytes distinguish manual formatting edits as well as value edits.
pub(crate) fn version(path: &Path) -> Result<Option<Vec<u8>>, String> {
    match fs::metadata(path) {
        Ok(_) => crate::file::read_bounded(path).map(Some),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

/// Stages beside the destination, rechecks the observed bytes, then replaces it.
/// Non-cooperating writers can still race the final check and OS rename.
pub(crate) fn replace_checked(
    path: &Path,
    expected: &Option<Vec<u8>>,
    bytes: &[u8],
) -> Result<(), String> {
    if fs::metadata(path).is_ok_and(|metadata| metadata.permissions().readonly()) {
        return Err("Settings file is read-only; preview was not saved".into());
    }
    if version(path)? != *expected {
        return Err("File changed externally; revert and inspect again".into());
    }
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let name = path
        .file_name()
        .ok_or("The destination must be a file")?
        .to_string_lossy();
    let temporary = parent.join(format!(
        ".{name}.{}.{}.tmp",
        std::process::id(),
        NEXT_FILE.fetch_add(1, Ordering::Relaxed)
    ));
    let result = (|| -> Result<(), String> {
        let mut staged = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .map_err(|e| e.to_string())?;
        staged.write_all(bytes).map_err(|e| e.to_string())?;
        staged.sync_all().map_err(|e| e.to_string())?;
        if let Ok(metadata) = fs::metadata(path) {
            if metadata.permissions().readonly() {
                return Err("Settings became read-only while saving".into());
            }
            staged
                .set_permissions(metadata.permissions())
                .map_err(|e| e.to_string())?;
        }
        drop(staged);
        if version(path)? != *expected {
            return Err("File changed while saving; original left untouched".into());
        }
        fs::rename(&temporary, path).map_err(|e| format!("Cannot replace settings: {e}"))
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}
