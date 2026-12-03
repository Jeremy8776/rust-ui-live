//! `promote`: move a finished workbench design into its real place, then prove nothing broke.
//!
//! 1. Read the design's `// target: PATH :: FUNCTION` line and splice the function in.
//! 2. On a new Git branch, `cargo check` the target package and every workspace package that
//!    depends on it, then run the target package's tests. One Cargo process at a time.
//! 3. Render the real target function in the workbench with the same sample data and diff it
//!    against the last live workbench frame (or a fresh render of the draft).
//! 4. Commit the target file locally when every step passes; otherwise leave it uncommitted on
//!    the branch and report what broke. Nothing is pushed.
mod splice;
mod workspace;

use rust_ui_live_core::frame::{diff, diff_image, read_png, write_png};
use serde_json::json;
use std::{
    path::{Path, PathBuf},
    process::Command,
    time::Instant,
};

pub const HELP: &str = "rust-ui-live promote --design PATH [--jobs N] [--branch NAME] [--frames DIR] [--no-commit] [--dry-run]\n\nMoves the function a workbench design file names on its `// target: PATH :: FUNCTION` line\ninto that file on a new local branch, then runs `cargo check` on the target package and its\nworkspace dependents, the target package's tests, and a pixel comparison of the real function\nagainst the last workbench frame. Commits locally only when every step passes; never pushes.\n\n--design PATH  Design file inside the workbench crate (its name selects the design)\n--jobs N       Cargo jobs (default 8)\n--branch NAME  Branch to create (default promote/FUNCTION-UNIXTIME)\n--frames DIR   Live frames folder (default .local/workbench/NAME/frames under the workspace)\n--no-commit    Run every check but leave the change uncommitted\n--dry-run      Show the target, packages and checks without changing anything\n\nExit code 0: safe and committed. 1: a check failed. 2: could not start.";

struct Options {
    design: PathBuf,
    jobs: u32,
    branch: Option<String>,
    frames: Option<PathBuf>,
    commit: bool,
    dry_run: bool,
}

struct Step {
    name: String,
    ok: bool,
    seconds: f64,
    detail: String,
}

/// Returns whether the promotion was safe.
pub fn run(mut args: impl Iterator<Item = String>) -> Result<bool, String> {
    let mut o = Options {
        design: PathBuf::new(),
        jobs: 8,
        branch: None,
        frames: None,
        commit: true,
        dry_run: false,
    };
    while let Some(flag) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{flag} needs a value"));
        match flag.as_str() {
            "--help" | "-h" => {
                println!("{HELP}");
                return Ok(true);
            }
            "--design" => o.design = PathBuf::from(value()?),
            "--jobs" => o.jobs = value()?.parse().map_err(|_| "--jobs needs a number")?,
            "--branch" => o.branch = Some(value()?),
            "--frames" => o.frames = Some(PathBuf::from(value()?)),
            "--no-commit" => o.commit = false,
            "--dry-run" => o.dry_run = true,
            _ => return Err(format!("Unknown option '{flag}'; use promote --help")),
        }
    }
    if o.design.as_os_str().is_empty() {
        return Err("--design is required".into());
    }
    promote(o)
}

fn promote(o: Options) -> Result<bool, String> {
    let started = Instant::now();
    let design_path = norm(&o.design);
    let design_src = read(&design_path)?;
    let target = splice::target(&design_src)?;
    let name = design_path
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or("Design file needs a name")?
        .to_owned();
    let metadata = output(
        Command::new("cargo")
            .args(["metadata", "--no-deps", "--format-version", "1"])
            .current_dir(design_path.parent().ok_or("Design file has no folder")?),
    )?;
    let ws = workspace::parse(&metadata, norm)?;
    let target_path = norm(&ws.root.join(&target.path));
    let target_pkg = ws
        .owner(&target_path)
        .ok_or_else(|| format!("{} is not in a workspace package", target.path))?;
    let bench_pkg = ws
        .owner(&design_path)
        .ok_or("The design file is not in a workspace package")?;
    let dependents = ws.dependents(target_pkg);
    let mut checked = vec![target_pkg.name.as_str()];
    checked.extend(dependents.iter().map(|p| p.name.as_str()));
    let old = read(&target_path)?;
    let new = splice::splice(&design_src, &old, &target.function)?;
    println!(
        "promote {name} -> {} :: {}\npackages checked: {}\ntests: {}\nworkbench: {}",
        target.path,
        target.function,
        checked.join(", "),
        target_pkg.name,
        bench_pkg.name
    );
    if new == old {
        println!("The target already matches the design. Nothing to promote.");
        return Ok(true);
    }
    if o.dry_run {
        println!("Dry run: nothing changed.");
        return Ok(true);
    }

    let root = ws.root.clone();
    let git = |args: &[&str]| output(Command::new("git").arg("-C").arg(&root).args(args));
    if !git(&["status", "--porcelain", "--", &target.path])?
        .trim()
        .is_empty()
    {
        return Err(format!(
            "{} has uncommitted changes; commit or revert them first",
            target.path
        ));
    }
    let from = git(&["branch", "--show-current"])?.trim().to_owned();
    let branch = o.branch.clone().unwrap_or_else(|| {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        format!("promote/{}-{secs}", target.function)
    });
    git(&["switch", "-c", &branch])?;
    println!("branch {branch} (from {from})");
    std::fs::write(&target_path, &new).map_err(|e| format!("{}: {e}", target_path.display()))?;

    let logs = root.join(".local/promote").join(branch.replace('/', "-"));
    std::fs::create_dir_all(&logs).map_err(|e| e.to_string())?;
    let jobs = o.jobs.to_string();
    let mut steps = Vec::new();
    let mut cargo = |label: &str, log: &str, args: Vec<&str>| -> bool {
        let mut command = Command::new("cargo");
        // Cargo options go before any `--`, which passes the rest to the program.
        command
            .arg(args[0])
            .args(["-j", &jobs, "--locked"])
            .args(&args[1..])
            .current_dir(&root);
        let step = run_step(label, &mut command, &logs.join(log));
        let ok = step.ok;
        print_step(&step);
        steps.push(step);
        ok
    };
    let mut check_args = vec!["check"];
    checked.iter().for_each(|p| check_args.extend(["-p", p]));
    let snapshot = logs.join("snapshot");
    let snapshot_arg = snapshot.to_string_lossy().into_owned();
    let passed = cargo(
        &format!("check {}", checked.join(", ")),
        "check.log",
        check_args,
    ) && cargo(
        &format!("test {}", target_pkg.name),
        "test.log",
        vec!["test", "-p", &target_pkg.name],
    ) && cargo(
        "render target in workbench",
        "snapshot.log",
        vec![
            "run",
            "-p",
            &bench_pkg.name,
            "--",
            "--design",
            &name,
            "--snapshot",
            &snapshot_arg,
        ],
    );
    let mut pixels = json!(null);
    let mut safe = passed;
    if passed {
        let frames = o
            .frames
            .clone()
            .map(|f| norm(&f))
            .unwrap_or_else(|| root.join(".local/workbench").join(&name).join("frames"));
        let step = compare(&snapshot, &frames, &logs, &mut pixels);
        safe = step.ok;
        print_step(&step);
        steps.push(step);
    }

    let mut commit = None;
    if safe && o.commit {
        let message = format!(
            "Promote the {name} design to {} :: {}",
            target.path, target.function
        );
        git(&["commit", "-m", &message, "--", &target.path])?;
        commit = Some(git(&["rev-parse", "--short", "HEAD"])?.trim().to_owned());
    }
    let seconds = started.elapsed().as_secs_f64();
    let report = json!({
        "design": name, "target": target.path, "function": target.function,
        "branch": branch, "from": from, "safe": safe, "commit": commit, "seconds": seconds,
        "pixels": pixels,
        "steps": steps.iter().map(|s| json!({"name": s.name, "ok": s.ok, "seconds": s.seconds, "detail": s.detail})).collect::<Vec<_>>(),
    });
    let report_path = logs.join("report.json");
    let _ = std::fs::write(
        &report_path,
        serde_json::to_string_pretty(&report).unwrap_or_default(),
    );
    match (&commit, safe) {
        (Some(sha), _) => {
            println!("SAFE: committed {sha} on {branch} in {seconds:.1} s. Not pushed.")
        }
        (None, true) => {
            println!("SAFE: left uncommitted on {branch} (--no-commit) in {seconds:.1} s.")
        }
        (None, false) => println!(
            "NOT SAFE: the change is uncommitted on {branch}. Logs and report: {}\nTo discard: git restore {} && git switch {from}",
            logs.display(),
            target.path
        ),
    }
    Ok(safe)
}

/// Compare the real target's render with the last live frame, else with a fresh draft render.
fn compare(snapshot: &Path, frames: &Path, logs: &Path, pixels: &mut serde_json::Value) -> Step {
    let started = Instant::now();
    let result = (|| -> Result<(bool, String), String> {
        let target = read_png(&snapshot.join("target.png"))?;
        let latest = std::fs::read_dir(frames).ok().and_then(|entries| {
            entries
                .filter_map(|e| e.ok()?.file_name().into_string().ok())
                .filter(|n| {
                    n.starts_with("frame-") && n.ends_with(".png") && !n.ends_with(".diff.png")
                })
                .max()
        });
        let live = latest.and_then(|n| Some((read_png(&frames.join(&n)).ok()?, n)));
        let (reference, label) = match live {
            Some((frame, n)) if (frame.width, frame.height) == (target.width, target.height) => {
                (frame, format!("last workbench frame {n}"))
            }
            _ => (
                read_png(&snapshot.join("draft.png"))?,
                "fresh draft render".into(),
            ),
        };
        let summary = diff(&reference, &target);
        if summary.changed_pixels > 0
            && let Some(image) = diff_image(&reference, &target)
        {
            write_png(&logs.join("target-vs-reference.diff.png"), &image)?;
        }
        *pixels = json!({"reference": label, "diff": summary});
        Ok((
            summary.changed_pixels == 0,
            format!(
                "{} of {} pixels changed against {label}",
                summary.changed_pixels, summary.total_pixels
            ),
        ))
    })();
    let (ok, detail) = result.unwrap_or_else(|e| (false, e));
    Step {
        name: "pixel comparison".into(),
        ok,
        seconds: started.elapsed().as_secs_f64(),
        detail,
    }
}

fn run_step(name: &str, command: &mut Command, log: &Path) -> Step {
    let started = Instant::now();
    let (ok, detail) = match command.output() {
        Ok(out) => {
            let text = format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            let _ = std::fs::write(log, &text);
            let errors: Vec<&str> = text
                .lines()
                .filter(|l| {
                    l.starts_with("error")
                        || l.trim_start().starts_with("--> ")
                        || l.contains("FAILED")
                        || l.contains("panicked")
                })
                .take(12)
                .collect();
            (out.status.success(), errors.join("\n"))
        }
        Err(e) => (false, format!("could not start: {e}")),
    };
    Step {
        name: name.into(),
        ok,
        seconds: started.elapsed().as_secs_f64(),
        detail,
    }
}

fn print_step(step: &Step) {
    let mark = if step.ok { "[ok]  " } else { "[FAIL]" };
    println!("{mark} {} ({:.1} s)", step.name, step.seconds);
    if !step.detail.is_empty() && (!step.ok || step.name == "pixel comparison") {
        step.detail.lines().for_each(|l| println!("       {l}"));
    }
}

fn output(command: &mut Command) -> Result<String, String> {
    let out = command.output().map_err(|e| format!("{command:?}: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "{command:?} failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// Absolute path without the Windows `\\?\` prefix, so Cargo's and ours compare equal.
fn norm(path: &Path) -> PathBuf {
    let full = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let text = full.to_string_lossy();
    PathBuf::from(text.strip_prefix(r"\\?\").unwrap_or(&text).to_string())
}
