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
    /// Source directories whose function bodies may be patched. They are watched too.
    pub patch_roots: Vec<PathBuf>,
    /// Cargo features added to patch builds only.
    pub patch_features: Option<String>,
    pub dx: PathBuf,
    pub patch_timeout: std::time::Duration,
}

impl Options {
    pub fn parse(args: Vec<String>) -> Result<Option<Self>, String> {
        // Everything after `--` belongs to the app, including its own --help.
        let mut own = args.iter().take_while(|a| *a != "--");
        if own.any(|a| a == "--help" || a == "-h") {
            println!(
                "Ordered live updates: runtime data -> eligible code patch -> rebuild/restart -> recovery\n\nrust-ui-live dev --sample egui|egui-library|iced [--experimental-hotpatch] [--restart-only]\nrust-ui-live dev --manifest-path PATH --package NAME [--bin NAME] [--features FEATURES] [--watch PATH] [--run-dir PATH] [--experimental-hotpatch --patch-root PATH [--patch-features FEATURES]] -- APP_ARGS\n\nOptional --dx PATH selects dx; --patch-timeout-ms N bounds patch acknowledgement, without compile time (default 15000). Hot-patching is opt-in and needs Windows. The egui samples are configured already. For your own app, repeat --patch-root for each source directory whose function bodies may be patched, and use --patch-features for the Cargo features that connect the app to dx. Both need --experimental-hotpatch; add --restart-only to switch patching off and keep the rest of the command. Types/signatures and edits outside those directories rebuild and restart, then patching resumes. Invalid Rust waits for the next save. After a type error, patching resumes once a corrected save has built. Any other failed patch falls back to native rebuilds for the rest of the run. Closing the app window stops the runner. Decisions are recorded in RUN_DIR/updates.jsonl.\n\nRepeat --watch for external source roots or a particular non-Rust asset. Defaults to the manifest directory. Directory watches include Rust, TOML, TSV and shader files, skipping target, .git, .local, .worktrees, .claude and node_modules.\nCustom APP_ARGS must contain {{session}}; {{state}} and {{run}} are optional placeholders for absolute paths. The app must create a Rust UI Live session and honour Close. Restore behaviour belongs to the app.\n\nCtrl+C or create RUN_DIR/stop to stop. Dirty previews block replacement and are left running on stop; in a hot-patch session the runner waits for them, and a second Ctrl+C or a new stop file stops it at once. Builds use --locked and -j 8, one at a time. Rust and Cargo required; no Python or PowerShell."
            );
            return Ok(None);
        }
        let mut hotpatch = false;
        let mut restart_only = false;
        let mut patch_roots = Vec::new();
        let mut patch_features = None;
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
                "--patch-root" => patch_roots.push(PathBuf::from(value)),
                "--patch-features" => patch_features = Some(value),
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
            if package.is_some()
                || binary.is_some()
                || !app_args.is_empty()
                || !patch_roots.is_empty()
                || patch_features.is_some()
            {
                return Err(
                    "--sample cannot be combined with --package, --bin, --patch-root, --patch-features or custom app arguments"
                        .into(),
                );
            }
            // The library sample's second root is a library crate with public boundaries.
            let sources: &[&str] = match sample.as_str() {
                "egui" => &["examples/egui-preview/src"],
                "egui-library" => &["examples/egui-library/src", "examples/egui-library/ui/src"],
                _ => &[],
            };
            let directory = manifest.parent().unwrap_or(&manifest);
            patch_roots.extend(sources.iter().map(|source| directory.join(source)));
            patch_features = Some("hotpatch".into());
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
        } else if !hotpatch
            && !restart_only
            && (!patch_roots.is_empty() || patch_features.is_some())
        {
            return Err(
                "--patch-root and --patch-features have no effect without hot-patching; add --experimental-hotpatch"
                    .into(),
            );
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
        let resolve = |name: &str, paths: Vec<PathBuf>| {
            paths
                .into_iter()
                .map(|p| {
                    p.canonicalize()
                        .map_err(|e| format!("{name} {}: {e}", p.display()))
                })
                .collect::<Result<Vec<_>, _>>()
        };
        let mut watch = resolve("Watch path", watch)?;
        let patch_roots = resolve("Patch root", patch_roots)?;
        // An edit that is not seen cannot be patched.
        watch.extend(patch_roots.iter().cloned());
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
            patch_roots,
            patch_features,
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
    fn parse(args: &[&str]) -> Result<Options, String> {
        // Tests run in the package directory.
        let common = ["--manifest-path", "../../Cargo.toml"];
        let args = common.iter().chain(args).map(|a| a.to_string()).collect();
        Options::parse(args).map(Option::unwrap)
    }

    #[test]
    fn an_apps_patch_source_is_configured_and_watched_and_the_samples_have_theirs() {
        let app = |extra: &[&str]| {
            let mut args = vec!["--package", "my-app", "--watch", "../core/src"];
            args.extend(extra);
            args.extend(["--", "--live", "{session}"]);
            parse(&args)
        };
        let plain = app(&["--experimental-hotpatch"]).unwrap();
        assert!(plain.patch_roots.is_empty() && plain.patch_features.is_none());
        let options = app(&[
            "--experimental-hotpatch",
            "--patch-root",
            "src",
            "--patch-features",
            "live",
        ])
        .unwrap();
        assert!(options.hotpatch);
        let source = PathBuf::from("src").canonicalize().unwrap();
        assert_eq!(options.patch_roots, std::slice::from_ref(&source));
        assert!(options.watch.contains(&source) && options.watch.len() == 2);
        assert_eq!(options.patch_features.as_deref(), Some("live"));
        let missing = app(&["--experimental-hotpatch", "--patch-root", "missing"]);
        assert!(missing.err().unwrap().starts_with("Patch root missing"));

        let sample = parse(&["--sample", "egui-library"]).unwrap();
        assert_eq!(sample.patch_roots.len(), 2);
        assert_eq!(sample.patch_features.as_deref(), Some("hotpatch"));
        assert!(parse(&["--sample", "iced"]).unwrap().patch_roots.is_empty());
        assert!(parse(&["--sample", "egui", "--patch-root", "src"]).is_err());
    }

    #[test]
    fn patch_settings_without_hot_patching_are_refused_unless_it_is_switched_off() {
        let app = |extra: &[&str]| {
            let args = [&["--package", "my-app"][..], extra, &["--", "{session}"]].concat();
            parse(&args)
        };
        for setting in [["--patch-root", "src"], ["--patch-features", "live"]] {
            let error = app(&setting).err().unwrap();
            assert!(error.contains("add --experimental-hotpatch"), "{error}");
            let restart_only = app(&[&setting[..], &["--restart-only"]].concat()).unwrap();
            assert!(!restart_only.hotpatch);
        }
        assert!(app(&[]).is_ok());
        assert!(!parse(&["--sample", "egui"]).unwrap().hotpatch);
    }

    #[test]
    fn only_flags_before_the_separator_are_the_runners() {
        for help in ["--help", "-h"] {
            let own = vec!["--package".into(), "my-app".into(), help.into()];
            assert!(Options::parse(own).unwrap().is_none());
            let options = parse(&["--package", "my-app", "--", "{session}", help]).unwrap();
            assert_eq!(options.args, ["{session}", help]);
        }
    }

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
            patch_roots: vec![],
            patch_features: None,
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
