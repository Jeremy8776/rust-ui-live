//! Local control seen from a client: wakes, bounded responses, frame failures and manifest errors.
use super::{Fixture, document, text, text_schema, titled};
use crate::{EditSession, Frame, LiveFile, Operation, Response, Runtime, SessionInfo, call};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

fn spacing(value: u32) -> BTreeMap<String, Value> {
    [("spacing".into(), json!(value))].into()
}

fn inspect(manifest: &Path) -> Response {
    call(manifest, Operation::Inspect, None, BTreeMap::new()).unwrap()
}

/// Frames are stored by the worker after `record_frame` returns.
fn inspect_until(manifest: &Path, ready: impl Fn(&Response) -> bool) -> Response {
    for _ in 0..200 {
        let response = inspect(manifest);
        if ready(&response) {
            return response;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("the expected response did not arrive");
}

#[test]
fn only_changes_and_requests_for_the_host_wake_it() {
    let fixture = Fixture::new();
    fixture.write(&text(12));
    let manifest = fixture.0.join("session.json");
    let wakes = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&wakes);
    let runtime = Runtime::start(
        EditSession::new(fixture.loader()),
        false,
        Some(manifest.clone()),
        move || {
            counter.fetch_add(1, Ordering::Relaxed);
        },
    )
    .unwrap();
    let count = || wakes.load(Ordering::Relaxed);
    for _ in 0..20 {
        assert!(inspect(&manifest).ok);
    }
    assert_eq!(count(), 0, "inspect only reads");

    let original = fs::read(&manifest).unwrap();
    let mut info: SessionInfo = serde_json::from_slice(&original).unwrap();
    info.token = "incorrect".into();
    fs::write(&manifest, serde_json::to_vec(&info).unwrap()).unwrap();
    assert!(call(&manifest, Operation::Capture, None, BTreeMap::new()).is_err());
    fs::write(&manifest, original).unwrap();
    assert_eq!(count(), 0, "an unauthenticated client cannot wake the app");

    // Refused as stale, but checking it read a new file that the host must draw.
    let stale = runtime.snapshot().revision;
    fixture.write(&text(30));
    let refused = call(&manifest, Operation::Preview, Some(stale), spacing(20)).unwrap();
    assert!(!refused.ok);
    assert_eq!(count(), 1);
    assert_eq!(runtime.snapshot().document, document(30));

    let revision = refused.state.revision;
    assert!(
        call(&manifest, Operation::Preview, Some(revision), spacing(20))
            .unwrap()
            .ok
    );
    assert_eq!(count(), 2);
    assert_eq!(runtime.snapshot().document, document(20));

    assert!(
        call(&manifest, Operation::Capture, None, BTreeMap::new())
            .unwrap()
            .ok
    );
    assert_eq!(count(), 3);

    let revision = runtime.snapshot().revision;
    let reverted = call(
        &manifest,
        Operation::Revert,
        Some(revision),
        BTreeMap::new(),
    )
    .unwrap();
    assert_eq!(count(), 4);
    let closed = call(
        &manifest,
        Operation::Close,
        Some(reverted.state.revision),
        BTreeMap::new(),
    )
    .unwrap();
    assert!(closed.ok && runtime.close_requested());
    assert_eq!(count(), 5);
}

#[test]
fn an_oversized_response_still_reports_the_outcome_and_state() {
    let fixture = Fixture::new();
    fixture.write(&text(12));
    let manifest = fixture.0.join("session.json");
    let runtime = Runtime::start(
        EditSession::new(fixture.loader()),
        false,
        Some(manifest.clone()),
        || {},
    )
    .unwrap();
    runtime.record_observation(json!("x".repeat(300 * 1024)));
    let revision = runtime.snapshot().revision;
    let applied = call(&manifest, Operation::Preview, Some(revision), spacing(20)).unwrap();
    let error = applied.error.unwrap();
    assert!(!applied.ok);
    assert!(error.contains("request completed"), "{error}");
    assert!(error.contains("response was too large"), "{error}");
    assert!(applied.observation.is_none());
    assert!(applied.state.dirty);
    assert_eq!(applied.state.document, document(20));

    let stale = call(&manifest, Operation::Preview, Some(revision), spacing(24)).unwrap();
    let error = stale.error.unwrap();
    assert!(
        error.contains("Stale") && error.contains("too large"),
        "{error}"
    );
}

#[test]
fn state_values_too_large_to_send_are_left_out_of_the_response() {
    let fixture = Fixture::new();
    let manifest = fixture.0.join("session.json");
    let baseline = titled(&"x".repeat(300 * 1024));
    let file = LiveFile::new(fixture.path(), text_schema(400_000), baseline).unwrap();
    let _runtime =
        Runtime::start(EditSession::new(file), false, Some(manifest.clone()), || {}).unwrap();
    let response = inspect(&manifest);
    assert!(!response.ok);
    assert!(response.error.unwrap().contains("state values"));
    assert!(response.state.document.values.is_empty());
}

#[test]
fn a_frame_that_cannot_be_stored_is_reported_until_one_is() {
    let fixture = Fixture::new();
    let manifest = fixture.0.join("session.json");
    let runtime = Runtime::start(
        EditSession::new(fixture.loader()),
        false,
        Some(manifest.clone()),
        || {},
    )
    .unwrap();
    let frame = Frame::new(1, 1, vec![0; 4]).unwrap();
    let frames = fixture.0.join("session.frames");
    fs::remove_dir(&frames).unwrap();
    runtime.record_frame(frame.clone(), Default::default());
    let failed = inspect_until(&manifest, |response| response.frame_error.is_some());
    assert!(failed.ok && failed.frame.is_none());
    assert!(failed.frame_error.unwrap().contains("Cannot store frame"));

    fs::create_dir(&frames).unwrap();
    runtime.record_frame(frame, Default::default());
    let stored = inspect_until(&manifest, |response| response.frame.is_some());
    assert_eq!(stored.frame_error, None);
}

#[test]
fn session_manifest_errors_name_the_manifest_and_not_the_settings() {
    let fixture = Fixture::new();
    let manifest = fixture.0.join("session.json");
    let shown = manifest.display().to_string();
    let missing = call(&manifest, Operation::Inspect, None, BTreeMap::new()).unwrap_err();
    assert!(
        missing.contains("session manifest") && missing.contains(&shown),
        "{missing}"
    );
    assert!(missing.contains("may not be running"), "{missing}");
    assert!(!missing.contains("settings"), "{missing}");

    fs::write(&manifest, "{").unwrap();
    let invalid = call(&manifest, Operation::Inspect, None, BTreeMap::new()).unwrap_err();
    assert!(
        invalid.contains("session manifest") && invalid.contains(&shown),
        "{invalid}"
    );
}
