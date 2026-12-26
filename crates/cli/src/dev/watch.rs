use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

pub type Stamp = BTreeMap<PathBuf, (SystemTime, u64)>;

/// A directory that holds build output, tools, version control or other checkouts, by name.
pub fn generated(directory: &Path) -> bool {
    matches!(
        directory.file_name().and_then(|s| s.to_str()),
        Some("target" | ".git" | ".local" | ".worktrees" | ".claude" | "node_modules")
    )
}

pub fn snapshot(paths: &[PathBuf]) -> Result<Stamp, String> {
    let mut result = BTreeMap::new();
    for path in paths {
        visit(path, true, &mut result).map_err(|e| format!("Watch {}: {e}", path.display()))?;
    }
    Ok(result)
}

fn visit(path: &Path, explicit: bool, out: &mut Stamp) -> std::io::Result<()> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    if metadata.file_type().is_symlink() {
        return Ok(());
    }
    if metadata.is_dir() {
        if !explicit && generated(path) {
            return Ok(());
        }
        for item in fs::read_dir(path)? {
            visit(&item?.path(), false, out)?;
        }
    } else if metadata.is_file()
        && (explicit
            || matches!(
                path.extension().and_then(|s| s.to_str()),
                Some("rs" | "toml" | "tsv" | "wgsl" | "glsl")
            )
            || path.file_name().is_some_and(|n| n == "Cargo.lock"))
    {
        out.insert(path.into(), (metadata.modified()?, metadata.len()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn editor_saves_and_removals_change_stamp_but_runtime_files_do_not() {
        let dir = std::env::temp_dir().join(format!("rust-ui-live-watch-{}", std::process::id()));
        fs::create_dir_all(dir.join(".local")).unwrap();
        fs::create_dir_all(dir.join(".worktrees/other-branch")).unwrap();
        fs::write(dir.join("ui.rs"), "before").unwrap();
        fs::write(dir.join("live.json"), "before").unwrap();
        let roots = [dir.clone()];
        let before = snapshot(&roots).unwrap();
        fs::write(dir.join("live.json"), "after").unwrap();
        fs::write(dir.join(".local/generated.rs"), "generated").unwrap();
        fs::write(dir.join(".worktrees/other-branch/ui.rs"), "unrelated").unwrap();
        assert_eq!(snapshot(&roots).unwrap(), before);
        fs::write(dir.join("ui.rs"), "a different source file").unwrap();
        assert_ne!(snapshot(&roots).unwrap(), before);
        fs::remove_file(dir.join("ui.rs")).unwrap();
        assert!(snapshot(&roots).unwrap().is_empty());
        // Only remove this test's explicit files, never a recursively computed directory.
        fs::remove_file(dir.join("live.json")).unwrap();
        fs::remove_file(dir.join(".local/generated.rs")).unwrap();
        fs::remove_dir(dir.join(".local")).unwrap();
        fs::remove_file(dir.join(".worktrees/other-branch/ui.rs")).unwrap();
        fs::remove_dir(dir.join(".worktrees/other-branch")).unwrap();
        fs::remove_dir(dir.join(".worktrees")).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
