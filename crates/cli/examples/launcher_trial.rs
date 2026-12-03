//! Direct native launcher-wrapper trial. No Python, shell helper or screen control.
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

struct Owned(Child);
impl Drop for Owned {
    fn drop(&mut self) {
        if self.0.try_wait().ok().flatten().is_none() {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}
fn rpc(
    path: &Path,
    op: Operation,
    revision: Option<u64>,
    values: BTreeMap<String, Value>,
) -> Response {
    call(path, op, revision, values).expect("private local fixture session")
}
fn wait(path: &Path, predicate: impl Fn(&Response) -> bool) -> Response {
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        if let Ok(r) = call(path, Operation::Inspect, None, BTreeMap::new())
            && r.observation.is_some()
            && predicate(&r)
        {
            return r;
        }
        thread::sleep(Duration::from_millis(20));
    }
    panic!("launcher observation timeout");
}
fn width(r: &Response, expected: f64) -> bool {
    r.observation.as_ref().is_some_and(|o| {
        o["ui_revision"] == r.state.revision
            && o["inner_size"][0]
                .as_f64()
                .is_some_and(|w| (w - expected).abs() < 2.0)
    })
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let binary = PathBuf::from(args.next().ok_or("expected wrapper executable")?).canonicalize()?;
    let head = args.next().ok_or("expected launcher source commit")?;
    let project = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let folder = project.join(".local").join(format!(
        "launcher-rust-check-{}",
        SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
    ));
    fs::create_dir_all(&folder)?;
    let folder = folder.canonicalize()?;
    let config = folder.join("live.json");
    let session = folder.join("session.json");
    let baseline = json!({"schema_version":1,"values":{"window_width":1280,"window_height":820,"theme":"dark","text_scale":100,"view":"grid","compact_density":false}});
    fs::write(&config, serde_json::to_vec(&baseline)?)?;
    let log = fs::File::create(folder.join("app.log"))?;
    let mut child = Owned(
        Command::new(&binary)
            .arg("--config")
            .arg(&config)
            .arg("--session")
            .arg(&session)
            .stdout(Stdio::from(log.try_clone()?))
            .stderr(Stdio::from(log))
            .spawn()?,
    );
    let initial = wait(&session, |r| r.state.error.is_none() && width(r, 1280.0));
    let initial_pid = initial.observation.as_ref().unwrap()["pid"].clone();
    let original = fs::read(&config)?;
    let p = rpc(
        &session,
        Operation::Preview,
        Some(initial.state.revision),
        BTreeMap::from([
            ("window_width".into(), json!(720)),
            ("theme".into(), json!("light")),
            ("text_scale".into(), json!(115)),
            ("view".into(), json!("table")),
            ("compact_density".into(), json!(true)),
        ]),
    );
    assert!(p.ok && p.state.dirty && fs::read(&config)? == original);
    let edited = wait(&session, |r| {
        r.state.revision == p.state.revision && width(r, 720.0)
    });
    let o = edited.observation.as_ref().unwrap();
    assert!(
        o["theme"] == "Light"
            && o["text_scale"] == 115
            && o["view"] == "Table"
            && o["compact_density"] == true
    );
    let undone = rpc(
        &session,
        Operation::Undo,
        Some(edited.state.revision),
        BTreeMap::new(),
    );
    wait(&session, |r| {
        r.state.revision == undone.state.revision && width(r, 1280.0)
    });
    let mut times = Vec::new();
    for w in [560, 720, 960, 1280] {
        let mut candidate = baseline.clone();
        candidate["values"]["window_width"] = json!(w);
        let started = Instant::now();
        fs::write(&config, serde_json::to_vec(&candidate)?)?;
        let observed = wait(&session, |r| {
            r.state.error.is_none()
                && r.state.document.values["window_width"] == w
                && width(r, f64::from(w))
        });
        times.push(started.elapsed().as_millis());
        let o = observed.observation.unwrap();
        assert_eq!(o["pid"], initial_pid);
        assert_eq!(o["pinned"], json!(["photocraft"]));
    }
    let current = rpc(&session, Operation::Inspect, None, BTreeMap::new());
    let preview = rpc(
        &session,
        Operation::Preview,
        Some(current.state.revision),
        BTreeMap::from([("window_width".into(), json!(960))]),
    );
    assert!(preview.ok);
    let saved = rpc(
        &session,
        Operation::Save,
        Some(preview.state.revision),
        BTreeMap::new(),
    );
    assert!(saved.ok && !saved.state.dirty);
    assert_eq!(
        serde_json::from_slice::<Value>(&fs::read(&config)?)?["values"]["window_width"],
        960
    );
    fs::write(&config, "{")?;
    let invalid = wait(&session, |r| r.state.error.is_some());
    assert_eq!(invalid.state.document.values["window_width"], 960);
    fs::write(&config, serde_json::to_vec(&baseline)?)?;
    let ready = wait(&session, |r| r.state.error.is_none() && width(r, 1280.0));
    assert!(
        rpc(
            &session,
            Operation::Close,
            Some(ready.state.revision),
            BTreeMap::new()
        )
        .ok
    );
    assert!(child.0.wait()?.success());
    assert!(!session.exists());
    let log = fs::OpenOptions::new()
        .append(true)
        .open(folder.join("app.log"))?;
    child = Owned(
        Command::new(&binary)
            .arg("--config")
            .arg(&config)
            .arg("--session")
            .arg(&session)
            .arg("--route")
            .arg("/settings/appearance")
            .stdout(Stdio::from(log.try_clone()?))
            .stderr(Stdio::from(log))
            .spawn()?,
    );
    let settings = wait(&session, |r| r.state.error.is_none() && width(r, 1280.0));
    let p = rpc(
        &session,
        Operation::Preview,
        Some(settings.state.revision),
        BTreeMap::from([("window_width".into(), json!(560))]),
    );
    assert!(p.ok);
    wait(&session, |r| {
        r.state.revision == p.state.revision && width(r, 560.0)
    });
    let reverted = rpc(
        &session,
        Operation::Revert,
        Some(p.state.revision),
        BTreeMap::new(),
    );
    assert!(
        rpc(
            &session,
            Operation::Close,
            Some(reverted.state.revision),
            BTreeMap::new()
        )
        .ok
    );
    assert!(child.0.wait()?.success());
    assert!(!session.exists());
    let result = json!({"head":head,"native_ui":true,"backend":"in-memory stand-in; commands discarded","checks":["native viewport resizing", "temporary theme/text/view/density preview", "undo", "four manual saves retain PID and pinned state", "explicit save", "invalid file retains last valid document", "Appearance settings at 560px", "clean close and session cleanup"],"save_to_app_and_viewport_ms":times,"measurement":"Polled app layout and OS viewport observation, not physical presentation"});
    fs::write(
        folder.join("result.json"),
        serde_json::to_vec_pretty(&result)?,
    )?;
    println!(
        "{}\nResults: {}",
        serde_json::to_string_pretty(&result)?,
        folder.display()
    );
    Ok(())
}
