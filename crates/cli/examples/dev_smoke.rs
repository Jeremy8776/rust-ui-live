//! CPU-only end-to-end runner check. Build with Cargo, then run this executable directly.
use rust_ui_live_core::{Operation, Response, call};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const HOST: &str = r#"
#[cfg(not(feature = "pilot"))]
compile_error!("The runner must preserve explicitly selected features");
use rust_ui_live_core::{Document, Schema, Property, PropertyKind, LiveFile, EditSession, Runtime};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::PathBuf, time::Duration};
const LABEL: &str = "first";
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = PathBuf::from(std::env::args().nth(1).ok_or("directory missing")?);
    let schema = Schema { schema_version: 1, properties: vec![Property { id: "value".into(), description: "fixture".into(), kind: PropertyKind::Number { min: 0.0, max: 10.0, unit: "".into() } }] };
    let baseline = Document { schema_version: 1, values: BTreeMap::from([("value".into(), json!(1))]) };
    let state: Value = std::fs::read(dir.join("state.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(json!({"name":"default", "counter":0}));
    let file = LiveFile::new(dir.join("live.json"), schema, baseline).map_err(std::io::Error::other)?;
    if LABEL == "bad-start" { return Err("fixture startup failure".into()); }
    let runtime = Runtime::start(EditSession::new(file), true, Some(dir.join("session.json")), || {}).map_err(std::io::Error::other)?;
    // The `quit` file stands in for the user closing the window.
    while !runtime.close_requested() && !dir.join("quit").exists() {
        let snapshot = runtime.snapshot();
        runtime.record_observation(json!({"label":LABEL, "pid":std::process::id(), "ui_revision":snapshot.revision, "state":state}));
        std::thread::sleep(Duration::from_millis(10));
    }
    std::fs::write(dir.join("state.json"), serde_json::to_vec(&state)?)?;
    Ok(())
}
"#;

fn request(
    session: &Path,
    op: Operation,
    rev: Option<u64>,
    changes: BTreeMap<String, Value>,
) -> Response {
    call(session, op, rev, changes).expect("fixture RPC")
}

fn wait(session: &Path, predicate: impl Fn(&Response) -> bool) -> Response {
    let deadline = Instant::now() + Duration::from_secs(30);
    while Instant::now() < deadline {
        if let Ok(response) = call(session, Operation::Inspect, None, BTreeMap::new())
            && predicate(&response)
        {
            return response;
        }
        thread::sleep(Duration::from_millis(30));
    }
    panic!("fixture observation timed out");
}

fn log_wait(path: &Path, needle: &str) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while Instant::now() < deadline {
        if fs::read_to_string(path).is_ok_and(|s| s.contains(needle)) {
            return;
        }
        thread::sleep(Duration::from_millis(50));
    }
    panic!("runner did not report {needle}");
}

fn exit(child: &mut Child) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(status) = child.try_wait().expect("wait runner") {
            assert!(status.success());
            return;
        }
        assert!(Instant::now() < deadline, "runner did not stop");
        thread::sleep(Duration::from_millis(30));
    }
}

fn start_runner(
    cli: &Path,
    root: &Path,
    run: &Path,
    target: &Path,
    log: &Path,
) -> std::io::Result<Child> {
    let log = fs::OpenOptions::new().create(true).append(true).open(log)?;
    Command::new(cli)
        .args(["dev", "--experimental-hotpatch", "--manifest-path"])
        .arg(root.join("Cargo.toml"))
        .args([
            "--package",
            "live-runner-fixture",
            "--features",
            "pilot",
            "--run-dir",
        ])
        .arg(run)
        .args(["--", "{run}", "{session}"])
        .env("CARGO_TARGET_DIR", target)
        .stdout(Stdio::from(log.try_clone()?))
        .stderr(Stdio::from(log))
        .spawn()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let project = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()?;
    let cli = std::env::current_exe()?
        .parent()
        .and_then(Path::parent)
        .ok_or("example location")?
        .join(format!("rust-ui-live{}", std::env::consts::EXE_SUFFIX));
    let root = project.join(".local").join(format!(
        "rust-dev-smoke-{}",
        SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
    ));
    let source = root.join("src/main.rs");
    let run = root.join("run");
    fs::create_dir_all(root.join("src"))?;
    fs::create_dir_all(&run)?;
    let core = "\"../../crates/core\"";
    fs::write(
        root.join("Cargo.toml"),
        format!(
            "[package]\nname=\"live-runner-fixture\"\nversion=\"0.0.0\"\nedition=\"2024\"\n[workspace]\n[features]\npilot=[]\n[dependencies]\nrust-ui-live-core={{path={core}}}\nserde_json=\"=1.0.154\"\n"
        ),
    )?;
    // Resolve to the versions this checkout uses, even if one has since been yanked.
    fs::copy(project.join("Cargo.lock"), root.join("Cargo.lock"))?;
    fs::write(&source, HOST)?;
    fs::write(
        run.join("live.json"),
        serde_json::to_vec(&json!({"schema_version":1,"values":{"value":1}}))?,
    )?;
    fs::write(
        run.join("state.json"),
        serde_json::to_vec(&json!({"name":"Preserve this", "counter":700}))?,
    )?;
    let target = project.join("target");
    let log = fs::File::create(root.join("initial-build.log"))?;
    assert!(
        Command::new("cargo")
            .args([
                "build",
                "--offline",
                "--features",
                "pilot",
                "-j",
                "8",
                "--manifest-path"
            ])
            .arg(root.join("Cargo.toml"))
            .arg("--target-dir")
            .arg(&target)
            .stdout(Stdio::from(log.try_clone()?))
            .stderr(Stdio::from(log))
            .status()?
            .success()
    );
    fs::write(&source, "invalid initial Rust source")?;
    let log_path = root.join("runner.log");
    let mut runner = start_runner(&cli, &root, &run, &target, &log_path)?;
    let session = run.join("session.json");
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        wait_event(&run, "build", "failed", 1);
        // The compiler's own error reaches the terminal, not only build.log.
        log_wait(&log_path, "error: could not compile `live-runner-fixture`");
        assert!(event_count(&run, "hotpatch", "unsupported") > 0);
        assert!(!session.exists());
        fs::write(&source, HOST).unwrap();
        let first = wait(&session, |r| {
            r.observation
                .as_ref()
                .is_some_and(|o| o["label"] == "first")
        });
        let pid = first.observation.as_ref().unwrap()["pid"].clone();
        let preview = request(
            &session,
            Operation::Preview,
            Some(first.state.revision),
            BTreeMap::from([("value".into(), json!(2))]),
        );
        assert!(preview.ok);
        fs::write(&source, HOST.replace("\"first\"", "\"second\"")).unwrap();
        log_wait(&log_path, "Save or revert");
        assert_eq!(
            request(&session, Operation::Inspect, None, BTreeMap::new())
                .observation
                .unwrap()["pid"],
            pid
        );
        let current = request(&session, Operation::Inspect, None, BTreeMap::new());
        assert!(
            request(
                &session,
                Operation::Revert,
                Some(current.state.revision),
                BTreeMap::new()
            )
            .ok
        );
        let second = wait(&session, |r| {
            r.observation
                .as_ref()
                .is_some_and(|o| o["label"] == "second" && o["pid"] != pid)
        });
        let second_pid = second.observation.as_ref().unwrap()["pid"].clone();
        assert_eq!(
            second.observation.as_ref().unwrap()["state"]["counter"],
            700
        );
        fs::write(&source, "this does not compile as Rust").unwrap();
        wait_event(&run, "build", "failed", 2);
        assert_eq!(
            request(&session, Operation::Inspect, None, BTreeMap::new())
                .observation
                .unwrap()["pid"],
            second_pid
        );
        fs::write(&source, HOST.replace("\"first\"", "\"third\"")).unwrap();
        let third = wait(&session, |r| {
            r.observation
                .as_ref()
                .is_some_and(|o| o["label"] == "third" && o["pid"] != second_pid)
        });
        let third_pid = third.observation.as_ref().unwrap()["pid"].clone();
        fs::write(&source, HOST.replace("\"first\"", "\"bad-start\"")).unwrap();
        wait_event(&run, "last-good", "applied", 1);
        let recovered = wait(&session, |r| {
            r.observation
                .as_ref()
                .is_some_and(|o| o["label"] == "third" && o["pid"] != third_pid)
        });
        let recovered_pid = recovered.observation.as_ref().unwrap()["pid"].clone();
        let builds = event_count(&run, "build", "trying");
        thread::sleep(Duration::from_secs(1));
        assert_eq!(
            event_count(&run, "build", "trying"),
            builds,
            "startup failure must not cause an automatic retry loop"
        );
        fs::write(&source, HOST.replace("\"first\"", "\"fourth\"")).unwrap();
        let fourth = wait(&session, |r| {
            r.observation
                .as_ref()
                .is_some_and(|o| o["label"] == "fourth" && o["pid"] != recovered_pid)
        });
        let third_pid = fourth.observation.as_ref().unwrap()["pid"].clone();
        assert_eq!(
            third.observation.as_ref().unwrap()["state"]["name"],
            "Preserve this"
        );
        fs::write(
            run.join("live.json"),
            r#"{"schema_version":1,"values":{"value":3}}"#,
        )
        .unwrap();
        let manual = wait(&session, |r| r.state.document.values["value"] == 3);
        assert_eq!(manual.observation.as_ref().unwrap()["pid"], third_pid);
        fs::write(run.join("stop"), "stop").unwrap();
        exit(&mut runner);
        assert!(!session.exists() && !run.join("runner.lock").exists());
        assert_eq!(event_count(&run, "app", "closed"), 0);

        let restarts = event_count(&run, "restart", "applied");
        // The user closes the window: the run ends instead of opening it again.
        runner = start_runner(&cli, &root, &run, &target, &log_path).unwrap();
        wait(&session, |r| {
            r.observation
                .as_ref()
                .is_some_and(|o| o["label"] == "fourth" && o["pid"] != third_pid)
        });
        // The app answers slightly before the runner has recorded the start.
        wait_event(&run, "restart", "applied", restarts + 1);
        let builds = event_count(&run, "build", "trying");
        fs::write(run.join("quit"), "quit").unwrap();
        exit(&mut runner);
        assert_eq!(event_count(&run, "app", "closed"), 1);
        assert_eq!(event_count(&run, "build", "trying"), builds);
        assert!(!session.exists() && !run.join("runner.lock").exists());
    }));
    if result.is_err() {
        // Ask only this owned session to revert and close during failed-test cleanup.
        if let Ok(r) = call(&session, Operation::Inspect, None, BTreeMap::new())
            && let Ok(r) = call(
                &session,
                Operation::Revert,
                Some(r.state.revision),
                BTreeMap::new(),
            )
        {
            let _ = call(
                &session,
                Operation::Close,
                Some(r.state.revision),
                BTreeMap::new(),
            );
        }
        let _ = fs::write(run.join("stop"), "stop");
        thread::sleep(Duration::from_secs(1));
        if runner.try_wait()?.is_none() {
            runner.kill()?;
            runner.wait()?;
        }
        return Err(format!("Runner smoke failed; see {}", log_path.display()).into());
    }
    let result = json!({"checks":["unsupported patch adapter falls back", "compiler errors are printed in the terminal", "initial build failure waits for corrected save", "failed startup restores verified executable without a retry loop", "corrected save recovers after failed startup", "build and launch", "dirty preview defers replacement", "revert permits restart", "state restored by host", "invalid source retains responsive old process", "valid source recovers", "manual data saves retain PID", "normal stop closes own app and removes manifest/lock", "an app closed by the user ends the run without a rebuild"], "platform": std::env::consts::OS, "host":"CPU-only stand-in", "runner":"Rust CLI, direct Cargo/process calls"});
    fs::write(
        root.join("result.json"),
        serde_json::to_vec_pretty(&result)?,
    )?;
    println!(
        "{}\nResults: {}",
        serde_json::to_string_pretty(&result)?,
        root.display()
    );
    Ok(())
}

fn event_count(run: &Path, step: &str, outcome: &str) -> usize {
    fs::read_to_string(run.join("updates.jsonl"))
        .unwrap_or_default()
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|event| event["step"] == step && event["outcome"] == outcome)
        .count()
}

fn wait_event(run: &Path, step: &str, outcome: &str, count: usize) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while Instant::now() < deadline {
        if event_count(run, step, outcome) >= count {
            return;
        }
        thread::sleep(Duration::from_millis(40));
    }
    panic!("runner did not report {step}/{outcome}");
}
