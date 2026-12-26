//! The private copy of an app's workspace that dx watches and builds.
//!
//! Invariants:
//! - It is generated build input. People edit the real source; only the runner writes here.
//! - It holds everything a build may read (sources, assets, build scripts, `.cargo`), but no
//!   build output, tools, version control or run directories.
//! - On Windows, copied files keep their modification time, so a new session's Cargo build
//!   compiles only what changed.
use super::{events::shown, policy::Sources, watch};
use serde_json::Value;
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    process::Command,
};

/// Where Cargo says an app's workspace and its build output are.
pub struct Workspace {
    pub root: PathBuf,
    pub target: PathBuf,
}

impl Workspace {
    pub fn of(manifest: &Path) -> Result<Self, String> {
        let metadata = metadata(manifest)?;
        let path = |key: &str| {
            metadata[key]
                .as_str()
                .map(PathBuf::from)
                .ok_or_else(|| format!("Cargo metadata has no {key}"))
        };
        Ok(Self {
            root: path("workspace_root")?
                .canonicalize()
                .map_err(|e| format!("Workspace: {e}"))?,
            target: path("target_directory")?,
        })
    }

    /// Removes the empty dependency archives that dx 0.7 leaves in the target directory.
    ///
    /// dx caches the workspace's own libraries in `<triple>/<profile>/libdeps-<hash>.a`, but
    /// only those built below the workspace it runs in. The snapshot builds into the app's
    /// target directory, so there are none and the file is empty. dx ignores it while creating
    /// it. The next session with unchanged libraries has the same hash, takes the file for a
    /// filled archive, and the linker rejects it as `unknown file type`.
    pub fn clear_empty_archives(&self) -> Result<(), String> {
        for triple in children(&self.target) {
            for path in children(&triple).iter().flat_map(|dir| children(dir)) {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                if name.starts_with("libdeps-")
                    && name.ends_with(".a")
                    && fs::metadata(&path).is_ok_and(|file| file.is_file() && file.len() == 0)
                {
                    fs::remove_file(&path).map_err(|e| format!("{}: {e}", shown(&path)))?;
                }
            }
        }
        Ok(())
    }
}

/// A directory's entries. None for a file or for a directory that does not exist yet.
fn children(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .collect()
}

pub struct Snapshot {
    root: PathBuf,
    pub dir: PathBuf,
}

impl Snapshot {
    /// Copies the workspace to `dir`, which must not exist, with `inputs` as the source text.
    /// `run_dir` is left out, wherever it is, because `dir` is inside it.
    pub fn create(
        workspace: &Workspace,
        dir: PathBuf,
        run_dir: &Path,
        inputs: &Sources,
    ) -> Result<Self, String> {
        let target = workspace.target.canonicalize().ok();
        let mut skipped = vec![run_dir];
        skipped.extend(target.as_deref());
        fs::create_dir(&dir).map_err(|e| format!("{}: {e}", shown(&dir)))?;
        copy(&workspace.root, &dir, &skipped)?;
        let snapshot = Self {
            root: workspace.root.clone(),
            dir,
        };
        for (path, bytes) in inputs {
            // The source may have changed since `inputs` was read. An equal file keeps its time.
            if let Ok(copied) = snapshot.locate(path)
                && fs::read(&copied).ok().as_ref() != Some(bytes)
            {
                write(&copied, bytes)?;
            }
        }
        Ok(snapshot)
    }

    /// The copy of a workspace file.
    fn locate(&self, path: &Path) -> Result<PathBuf, String> {
        path.strip_prefix(&self.root)
            .map(|relative| self.dir.join(relative))
            .map_err(|_| format!("{} is outside the app's workspace", shown(path)))
    }

    /// Hands an accepted edit to dx, which builds it.
    pub fn update(&self, path: &Path, bytes: &[u8]) -> Result<(), String> {
        write(&self.locate(path)?, bytes)
    }

    /// A dependency written as a relative path to a folder outside the workspace does not
    /// resolve from the copy. Say which one, before dx fails with a less direct message.
    ///
    /// shortcut: such a dependency means no patching; when an app needs one, copy the folder
    /// to the same relative place. An absolute path or a Git dependency works.
    pub fn check_dependencies(&self, manifest: &Path) -> Result<(), String> {
        match missing_dependency(&metadata(&self.locate(manifest)?)?) {
            Some(name) => Err(format!(
                "Dependency '{name}' is a relative path outside the workspace, which the compiler snapshot cannot reach. Use an absolute path or a Git dependency"
            )),
            None => Ok(()),
        }
    }
}

fn missing_dependency(metadata: &Value) -> Option<String> {
    let packages = metadata["packages"].as_array()?;
    packages
        .iter()
        .filter_map(|package| package["dependencies"].as_array())
        .flatten()
        .find(|dependency| {
            dependency["path"]
                .as_str()
                .is_some_and(|path| !Path::new(path).join("Cargo.toml").is_file())
        })
        .and_then(|dependency| dependency["name"].as_str())
        .map(str::to_owned)
}

/// Workspace layout only. This resolves and downloads nothing.
fn metadata(manifest: &Path) -> Result<Value, String> {
    let output = Command::new("cargo")
        .current_dir(manifest.parent().ok_or("Manifest has no directory")?)
        .args([
            "metadata",
            "--no-deps",
            "--format-version=1",
            "--manifest-path",
        ])
        .arg(manifest)
        .output()
        .map_err(|e| format!("Cannot start Cargo: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "Cannot read the workspace: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    serde_json::from_slice(&output.stdout).map_err(|e| e.to_string())
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", shown(parent)))?;
    }
    fs::write(path, bytes).map_err(|e| format!("{}: {e}", shown(path)))
}

/// Copies a directory's contents. Generated directories and `skipped` are left out.
fn copy(source: &Path, destination: &Path, skipped: &[&Path]) -> Result<(), String> {
    let failed = |path: &Path, error: std::io::Error| format!("{}: {error}", shown(path));
    for entry in fs::read_dir(source).map_err(|e| failed(source, e))? {
        let entry = entry.map_err(|e| failed(source, e))?;
        let (from, to) = (entry.path(), destination.join(entry.file_name()));
        let kind = entry.file_type().map_err(|e| failed(&from, e))?;
        if kind.is_dir() {
            if watch::generated(&from) || skipped.contains(&from.as_path()) {
                continue;
            }
            fs::create_dir(&to).map_err(|e| failed(&to, e))?;
            copy(&from, &to, skipped)?;
        } else if kind.is_file() {
            match fs::copy(&from, &to) {
                // An editor's temporary file can go between the listing and the copy.
                Err(error) if error.kind() == ErrorKind::NotFound && !from.exists() => {}
                result => {
                    result.map_err(|e| failed(&from, e))?;
                }
            }
        } else {
            return Err(format!(
                "{} is a link, which needs the rebuild backend",
                shown(&from)
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_snapshot_holds_build_inputs_and_the_given_source_but_no_build_output() {
        let base = std::env::temp_dir().join(format!("rust-ui-live-snap-{}", std::process::id()));
        fs::create_dir(&base).unwrap();
        let base = base.canonicalize().unwrap();
        let root = base.join("app");
        // The run directory and target directory are inside the workspace under other names.
        let (run, target) = (root.join("runs/one"), root.join("out"));
        for (path, text) in [
            ("Cargo.toml", "[workspace]"),
            (".cargo/config.toml", "[alias]"),
            ("ui/src/lib.rs", "saved later"),
            ("ui/src/same.rs", "same"),
            ("ui/assets/icon.svg", "<svg/>"),
            ("runs/one/session.json", "private"),
            ("runs/keep.txt", "keep"),
            ("out/debug/app.exe", "binary"),
            ("target/debug/app.exe", "binary"),
            (".git/HEAD", "ref"),
            (".claude/worktrees/x/src/lib.rs", "other checkout"),
        ] {
            write(&root.join(path), text.as_bytes()).unwrap();
        }
        let inputs = Sources::from([
            (root.join("ui/src/lib.rs"), b"read first".to_vec()),
            (root.join("ui/src/same.rs"), b"same".to_vec()),
            (base.join("elsewhere/lib.rs"), b"not ours".to_vec()),
        ]);
        let workspace = Workspace {
            root: root.clone(),
            target,
        };
        let snapshot =
            Snapshot::create(&workspace, run.join("compiler-snapshot"), &run, &inputs).unwrap();
        let read = |path: &str| fs::read_to_string(snapshot.dir.join(path)).ok();
        assert_eq!(read("ui/src/lib.rs").as_deref(), Some("read first"));
        assert_eq!(read("ui/assets/icon.svg").as_deref(), Some("<svg/>"));
        assert_eq!(read("runs/keep.txt").as_deref(), Some("keep"));
        assert!(read(".cargo/config.toml").is_some());
        for absent in ["runs/one", "out", "target", ".git", ".claude"] {
            assert!(!snapshot.dir.join(absent).exists(), "{absent}");
        }
        #[cfg(windows)]
        {
            let time = |dir: &Path| fs::metadata(dir.join("ui/src/same.rs")).unwrap().modified();
            assert_eq!(time(&root).unwrap(), time(&snapshot.dir).unwrap());
        }

        snapshot
            .update(&root.join("ui/src/lib.rs"), b"edited")
            .unwrap();
        assert_eq!(read("ui/src/lib.rs").as_deref(), Some("edited"));
        assert!(
            snapshot
                .update(&base.join("elsewhere/lib.rs"), b"no")
                .is_err()
        );
        // Only this test's own temporary directory.
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn only_empty_dependency_archives_are_removed_from_the_target_directory() {
        let target = std::env::temp_dir().join(format!("rust-ui-live-ar-{}", std::process::id()));
        let workspace = Workspace {
            root: target.clone(),
            target: target.clone(),
        };
        // No target directory yet, as before an app's first build.
        workspace.clear_empty_archives().unwrap();
        let dir = Path::new("x86_64-pc-windows-msvc/desktop-dev");
        for (name, text) in [
            ("libdeps-0a1b2c3d.a", ""),
            ("libdeps-4e5f6a7b.a", "!<arch>\n"),
            ("rlibs-0a1b2c3d.txt", ""),
            ("libother.a", ""),
        ] {
            write(&target.join(dir).join(name), text.as_bytes()).unwrap();
        }
        workspace.clear_empty_archives().unwrap();
        let left = |name: &str| target.join(dir).join(name).exists();
        assert!(!left("libdeps-0a1b2c3d.a"));
        for kept in ["libdeps-4e5f6a7b.a", "rlibs-0a1b2c3d.txt", "libother.a"] {
            assert!(left(kept), "{kept}");
        }
        // Only this test's own temporary directory.
        fs::remove_dir_all(&target).unwrap();
    }

    #[test]
    fn a_path_dependency_that_the_snapshot_cannot_reach_is_named() {
        let here = env!("CARGO_MANIFEST_DIR");
        let with = |path: Value| {
            json!({"packages":[{"dependencies":[
                {"name":"serde"}, {"name":"live-core","path":path}
            ]}]})
        };
        assert_eq!(missing_dependency(&with(json!(here))), None);
        assert_eq!(
            missing_dependency(&with(json!(Path::new(here).join("missing")))).as_deref(),
            Some("live-core")
        );
    }

    #[test]
    fn cargo_reports_the_workspace_root_of_a_member() {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .canonicalize()
            .unwrap();
        assert_eq!(Workspace::of(&manifest).unwrap().root, root);
    }
}
