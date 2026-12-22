use std::{ffi::OsString, path::PathBuf};

pub struct Options {
    pub manifest: PathBuf,
    pub package: String,
    pub features: Option<String>,
    pub binary: String,
    pub watch: Vec<PathBuf>,
    pub run_dir: PathBuf,
    pub args: Vec<String>,
    pub sample: bool,
    pub hotpatch: bool,
    pub dx: PathBuf,
    pub patch_timeout: std::time::Duration,
}

impl Options {
    pub fn parse(args: Vec<String>) -> Result<Option<Self>, String> {
        if args.iter().any(|a| a == "--help" || a == "-h") {
            println!(
                "Ordered live updates: runtime data -> eligible code patch -> rebuild/restart -> recovery\n\nrust-ui-live dev --sample egui|egui-library|iced [--experimental-hotpatch] [--restart-only]\nrust-ui-live dev --manifest-path PATH --package NAME [--bin NAME] [--features FEATURES] [--watch PATH] [--run-dir PATH] -- APP_ARGS\n\nOptional --dx PATH selects dx; --patch-timeout-ms N bounds patch acknowledgement (default 15000). Hot-patching is opt-in, currently qualified only for the Windows egui samples (egui-library keeps its UI in a library crate). Types/signatures and edits outside the sample's own source rebuild and restart, then patching resumes. Invalid Rust waits for the next save. A failed patch falls back to native rebuilds for the rest of the run. Decisions are recorded in RUN_DIR/updates.jsonl.\n\nRepeat --watch for external source roots or a particular non-Rust asset. Defaults to the manifest directory. Directory watches include Rust, TOML, TSV and shader files, skipping target, .git, .local and .worktrees.\nCustom APP_ARGS must contain {{session}}; {{state}} and {{run}} are optional placeholders for absolute paths. The app must create a Rust UI Live session and honour Close. Restore behaviour belongs to the app.\n\nCtrl+C or create RUN_DIR/stop to stop. Dirty previews block replacement and are left running on stop; in a hot-patch session the runner waits for them, and a second Ctrl+C or a new stop file stops it at once. Builds use --locked and -j 8, one at a time. Rust and Cargo required; no Python or PowerShell."
            );
            return Ok(None);
        }
        let mut hotpatch = false;
        let mut restart_only = false;
        let mut dx = None;
        let mut patch_timeout_ms = 15_000;
        let mut manifest = PathBuf::from("Cargo.toml");
        let mut package = None;
        let mut features = None;
        let mut binary = None;
        let mut watch = Vec::new();
        let mut run_dir = None;
        let mut sample = None;
        let mut app_args = Vec::new();
        let mut iter = args.into_iter();
        while let Some(flag) = iter.next() {
            if flag == "--" {
                app_args.extend(iter);
                break;
            }
            if flag == "--experimental-hotpatch" {
                hotpatch = true;
                continue;
            }
            if flag == "--restart-only" {
                restart_only = true;
                continue;
            }
            let value = iter.next().ok_or_else(|| format!("{flag} needs a value"))?;
            match flag.as_str() {
                "--dx" => dx = Some(PathBuf::from(value)),
                "--patch-timeout-ms" => {
                    patch_timeout_ms = value.parse::<u64>().map_err(|e| e.to_string())?;
                    if !(100..=300_000).contains(&patch_timeout_ms) {
                        return Err("Patch timeout must be 100..300000 ms".into());
                    }
                }
                "--manifest-path" => manifest = PathBuf::from(value),
                "--package" => package = Some(value),
                "--features" => features = Some(value),
                "--bin" => binary = Some(value),
                "--watch" => watch.push(PathBuf::from(value)),
                "--run-dir" => run_dir = Some(PathBuf::from(value)),
                "--sample" if ["egui", "egui-library", "iced"].contains(&value.as_str()) => {
                    sample = Some(value)
                }
                _ => return Err(format!("Unknown option or value '{flag}'; use dev --help")),
            }
        }
        let is_sample = sample.is_some();
        if let Some(sample) = sample {
            if package.is_some() || binary.is_some() || !app_args.is_empty() {
                return Err(
                    "--sample cannot be combined with --package, --bin or custom app arguments"
                        .into(),
                );
            }
            package = Some(
                match sample.as_str() {
                    "iced" => "rust-ui-live-iced",
                    "egui-library" => "rust-ui-live-library-demo",
                    _ => "rust-ui-live-demo",
                }
                .into(),
            );
            app_args = [
                "--config",
                "{run}/live.json",
                "--session",
                "{session}",
                "--status-file",
                "{state}",
                "--restore-state",
                "{state}",
            ]
            .map(str::to_owned)
            .to_vec();
        }
        let package = package.ok_or("Use --sample egui|egui-library|iced or --package NAME")?;
        let binary = binary.unwrap_or_else(|| package.clone());
        for name in [&package, &binary] {
            if name.is_empty()
                || !name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            {
                return Err(
                    "Package and binary names must contain only letters, digits, '-' or '_'".into(),
                );
            }
        }
        if !app_args.iter().any(|a| a.contains("{session}")) {
            return Err("App arguments must contain {session}; see dev --help".into());
        }
        let manifest = manifest
            .canonicalize()
            .map_err(|e| format!("Manifest: {e}"))?;
        let parent = manifest.parent().ok_or("Manifest has no parent")?;
        let run_dir = std::path::absolute(
            run_dir.unwrap_or_else(|| parent.join(".local").join(format!("dev-{binary}"))),
        )
        .map_err(|e| e.to_string())?;
        if watch.is_empty() {
            watch.push(parent.into());
        }
        if is_sample {
            watch.push(parent.join("crates/sample/defaults.json"));
        }
        let watch = watch
            .into_iter()
            .map(|p| {
                p.canonicalize()
                    .map_err(|e| format!("Watch path {}: {e}", p.display()))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let local_dx = parent
            .join(".local/tools/bin")
            .join(format!("dx{}", std::env::consts::EXE_SUFFIX));
        let dx = dx.unwrap_or_else(|| {
            if local_dx.exists() {
                local_dx
            } else {
                PathBuf::from("dx")
            }
        });
        // Relative tool paths are relative to the invoking terminal, not the compiler snapshot.
        let dx = if dx.components().count() > 1 {
            dx.canonicalize().unwrap_or(dx)
        } else {
            dx
        };
        Ok(Some(Self {
            manifest,
            package,
            features,
            binary,
            watch,
            run_dir,
            args: app_args,
            sample: is_sample,
            hotpatch: hotpatch && !restart_only,
            dx,
            patch_timeout: std::time::Duration::from_millis(patch_timeout_ms),
        }))
    }

    pub fn app_args(&self) -> Vec<OsString> {
        self.args
            .iter()
            .map(|arg| {
                // Replace with native paths, preserving Unicode and spaces without shell quoting.
                let mut result = OsString::new();
                let mut remaining = arg.as_str();
                let mut follows_path = false;
                while let Some(start) = remaining.find('{') {
                    append_literal(&mut result, &remaining[..start], follows_path);
                    remaining = &remaining[start..];
                    let (key, path) = if remaining.starts_with("{session}") {
                        ("{session}", self.run_dir.join("session.json"))
                    } else if remaining.starts_with("{state}") {
                        ("{state}", self.run_dir.join("state.json"))
                    } else if remaining.starts_with("{run}") {
                        ("{run}", self.run_dir.clone())
                    } else {
                        result.push("{");
                        follows_path = false;
                        remaining = &remaining[1..];
                        continue;
                    };
                    result.push(path);
                    follows_path = true;
                    remaining = &remaining[key.len()..];
                }
                append_literal(&mut result, remaining, follows_path);
                result
            })
            .collect()
    }
}

fn append_literal(result: &mut OsString, literal: &str, follows_path: bool) {
    // Windows canonical paths use the verbatim prefix. That prefix disables OS
    // slash normalisation, so a suffix such as {run}/live.json must use backslashes.
    // Normalise only a joined path suffix; leave unrelated arguments and URL prefixes alone.
    if cfg!(windows) && follows_path && literal.starts_with(['/', '\\']) {
        result.push(literal.replace('/', "\\"));
    } else {
        result.push(literal);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn canonical_run_path_with_appended_suffix_is_readable() {
        let dir = std::env::temp_dir().join(format!("rust-ui-live-path-{} ü", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        std::fs::create_dir(dir.join("nested")).unwrap();
        std::fs::write(dir.join("nested/live.json"), b"live settings").unwrap();
        let canonical = dir.canonicalize().unwrap();
        let options = Options {
            manifest: canonical.join("Cargo.toml"),
            package: "fixture".into(),
            features: None,
            binary: "fixture".into(),
            watch: vec![],
            run_dir: canonical.clone(),
            args: vec![
                "--config".into(),
                "{run}/nested/live.json".into(),
                "{session}".into(),
                "literal/http://unchanged".into(),
            ],
            sample: false,
            hotpatch: false,
            dx: "dx".into(),
            patch_timeout: std::time::Duration::from_secs(1),
        };
        let args = options.app_args();
        let read = std::fs::read(PathBuf::from(&args[1]));
        std::fs::remove_file(dir.join("nested/live.json")).unwrap();
        std::fs::remove_dir(dir.join("nested")).unwrap();
        std::fs::remove_dir(&dir).unwrap();
        assert_eq!(read.unwrap(), b"live settings");
        assert_eq!(args[2], canonical.join("session.json").into_os_string());
        assert_eq!(args[3], "literal/http://unchanged");
    }
}
