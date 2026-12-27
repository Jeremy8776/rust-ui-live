use super::{Fixture, document, schema, text, text_schema, titled};
use crate::{EditSession, LiveFile, Operation, Runtime, call, file::MAX_BYTES};
use serde_json::json;
use std::fs;

fn patch(spacing: u32) -> std::collections::BTreeMap<String, serde_json::Value> {
    [("spacing".into(), json!(spacing))].into()
}

#[test]
fn preview_refinement_undo_and_save_are_distinct_and_persist() {
    let fixture = Fixture::new();
    fixture.write(&text(12));
    let original = fs::read(fixture.path()).unwrap();
    let mut edit = EditSession::new(fixture.loader());
    edit.preview(edit.snapshot().revision, patch(20)).unwrap();
    assert_eq!(fs::read(fixture.path()).unwrap(), original);
    assert!(edit.snapshot().dirty);
    edit.preview(edit.snapshot().revision, patch(24)).unwrap();
    edit.undo(edit.snapshot().revision).unwrap();
    assert_eq!(edit.snapshot().document, document(20));
    edit.save(edit.snapshot().revision).unwrap();
    assert!(!edit.snapshot().dirty);
    assert!(!edit.snapshot().can_undo);
    assert_eq!(
        EditSession::new(fixture.loader()).snapshot().document,
        document(20)
    );
}

#[test]
fn stale_and_invalid_batches_cannot_change_preview_or_history() {
    let fixture = Fixture::new();
    fixture.write(&text(12));
    let mut edit = EditSession::new(fixture.loader());
    let revision = edit.snapshot().revision;
    let invalid = [("spacing".into(), json!(20)), ("unknown".into(), json!(1))].into();
    assert!(edit.preview(revision, invalid).is_err());
    assert_eq!(edit.snapshot().revision, revision);
    assert!(!edit.snapshot().can_undo);
    edit.preview(revision, patch(20)).unwrap();
    assert!(
        edit.preview(revision, patch(22))
            .unwrap_err()
            .contains("Stale")
    );
    assert_eq!(edit.snapshot().document, document(20));
}

#[test]
fn external_changes_block_save_and_undo_until_revert() {
    let fixture = Fixture::new();
    fixture.write(&text(12));
    let mut edit = EditSession::new(fixture.loader());
    edit.preview(edit.snapshot().revision, patch(20)).unwrap();
    fixture.write(&text(30));
    edit.poll();
    assert!(edit.snapshot().conflict);
    assert_eq!(edit.snapshot().document, document(20));
    let revision = edit.snapshot().revision;
    assert!(edit.save(revision).is_err());
    assert!(edit.undo(revision).is_err());
    assert_eq!(
        schema().parse(&fs::read(fixture.path()).unwrap()).unwrap(),
        document(30)
    );
    edit.revert(revision).unwrap();
    assert_eq!(edit.snapshot().document, document(30));
    assert!(!edit.snapshot().dirty);
}

#[test]
fn preview_can_create_a_missing_settings_file_explicitly() {
    let fixture = Fixture::new();
    let mut edit = EditSession::new(fixture.loader());
    edit.preview(edit.snapshot().revision, patch(20)).unwrap();
    assert!(!fixture.path().exists());
    edit.save(edit.snapshot().revision).unwrap();
    assert_eq!(
        schema().parse(&fs::read(fixture.path()).unwrap()).unwrap(),
        document(20)
    );
}

#[test]
fn saving_never_replaces_a_file_that_is_invalid_on_disk() {
    let fixture = Fixture::new();
    fixture.write(&text(12));
    let mut edit = EditSession::new(fixture.loader());
    let half_typed = "{ \"half\": ";
    fixture.write(half_typed);
    edit.poll();
    edit.preview(edit.snapshot().revision, patch(20)).unwrap();
    let error = edit.save(edit.snapshot().revision).unwrap_err();
    assert!(error.contains("invalid"), "{error}");
    assert_eq!(fs::read_to_string(fixture.path()).unwrap(), half_typed);
    assert!(edit.snapshot().dirty);
    assert_eq!(edit.snapshot().document, document(20));

    // Following the message leads back to a working save.
    edit.revert(edit.snapshot().revision).unwrap();
    fixture.write(&text(30));
    edit.poll();
    edit.preview(edit.snapshot().revision, patch(20)).unwrap();
    edit.save(edit.snapshot().revision).unwrap();
    assert_eq!(
        schema().parse(&fs::read(fixture.path()).unwrap()).unwrap(),
        document(20)
    );
}

#[test]
fn a_preview_too_large_to_load_again_is_refused_before_it_is_saved() {
    let fixture = Fixture::new();
    let file = LiveFile::new(fixture.path(), text_schema(200_000), titled("")).unwrap();
    let mut edit = EditSession::new(file);
    let title = |length: usize| [("title".to_owned(), json!("x".repeat(length)))].into();
    // The saved form is pretty JSON plus a newline.
    let overhead = serde_json::to_vec_pretty(&titled("")).unwrap().len() + 1;
    let largest = MAX_BYTES as usize - overhead;

    let error = edit
        .preview(edit.snapshot().revision, title(largest + 1))
        .unwrap_err();
    assert!(error.contains("128 KiB"), "{error}");
    assert!(!edit.snapshot().dirty && !edit.snapshot().can_undo);

    edit.preview(edit.snapshot().revision, title(largest))
        .unwrap();
    edit.save(edit.snapshot().revision).unwrap();
    assert_eq!(fs::metadata(fixture.path()).unwrap().len(), MAX_BYTES);
    assert_eq!(edit.snapshot().error, None);
    assert_eq!(edit.snapshot().document, titled(&"x".repeat(largest)));
}

#[test]
fn local_control_describes_edits_reports_observations_and_removes_its_manifest() {
    let fixture = Fixture::new();
    fixture.write(&text(12));
    let manifest = fixture.0.join("session.json");
    let runtime = Runtime::start(
        EditSession::new(fixture.loader()),
        true,
        Some(manifest.clone()),
        || {},
    )
    .unwrap();
    let describe = call(&manifest, Operation::Describe, None, Default::default()).unwrap();
    assert_eq!(describe.schema.unwrap().properties.len(), 2);
    let first = describe.state.revision;
    let preview = call(&manifest, Operation::Preview, Some(first), patch(20)).unwrap();
    assert!(preview.ok && preview.state.dirty);
    let stale = call(&manifest, Operation::Save, Some(first), Default::default()).unwrap();
    assert!(!stale.ok);
    let missing = call(&manifest, Operation::Save, None, Default::default()).unwrap();
    assert!(!missing.ok);
    runtime
        .record_observation(json!({"revision":preview.state.revision,"kind":"test_observation"}));
    let inspected = call(&manifest, Operation::Inspect, None, Default::default()).unwrap();
    assert_eq!(
        inspected.observation.unwrap()["revision"],
        preview.state.revision
    );
    let saved = call(
        &manifest,
        Operation::Save,
        Some(preview.state.revision),
        Default::default(),
    )
    .unwrap();
    assert!(saved.ok && !saved.state.dirty);
    drop(runtime);
    assert!(!manifest.exists());
}

#[test]
fn a_request_written_after_the_connection_is_accepted_still_gets_a_response() {
    use std::io::{Read, Write};
    let fixture = Fixture::new();
    fixture.write(&text(12));
    let manifest = fixture.0.join("session.json");
    let runtime = Runtime::start(
        EditSession::new(fixture.loader()),
        true,
        Some(manifest.clone()),
        || {},
    )
    .unwrap();
    let info: crate::SessionInfo = serde_json::from_slice(&fs::read(&manifest).unwrap()).unwrap();
    let mut stream = std::net::TcpStream::connect(info.address).unwrap();
    // Longer than a worker tick, so the worker accepts before any bytes exist.
    std::thread::sleep(std::time::Duration::from_millis(60));
    let request = json!({"token": info.token, "operation": "inspect", "expected_revision": null});
    stream.write_all(format!("{request}\n").as_bytes()).unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    assert!(response.contains("\"ok\":true"), "{response}");

    // A silent client is dropped within the request budget and does not stall later clients.
    let silent = std::net::TcpStream::connect(info.address).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(400));
    assert!(call(&manifest, Operation::Inspect, None, Default::default()).is_ok());
    drop(silent);
    drop(runtime);
}

#[test]
fn unauthenticated_control_does_not_return_application_state() {
    let fixture = Fixture::new();
    fixture.write(&text(12));
    let manifest = fixture.0.join("session.json");
    let runtime = Runtime::start(
        EditSession::new(fixture.loader()),
        true,
        Some(manifest.clone()),
        || {},
    )
    .unwrap();
    let original = fs::read(&manifest).unwrap();
    let mut info: crate::SessionInfo = serde_json::from_slice(&original).unwrap();
    info.token = "incorrect".into();
    fs::write(&manifest, serde_json::to_vec(&info).unwrap()).unwrap();
    assert!(call(&manifest, Operation::Inspect, None, Default::default()).is_err());
    fs::write(&manifest, original).unwrap();
    drop(runtime);
}

#[test]
fn invalid_external_save_advances_session_token_but_not_accepted_values() {
    let fixture = Fixture::new();
    fixture.write(&text(12));
    let mut session = EditSession::new(fixture.loader());
    let before = session.snapshot();
    fixture.write("{");
    session.poll();
    assert!(session.snapshot().revision > before.revision);
    assert_eq!(
        session.snapshot().accepted_revision,
        before.accepted_revision
    );
    assert_eq!(session.snapshot().document, before.document);
}

#[test]
fn two_clients_cannot_both_apply_the_same_expected_revision() {
    let fixture = Fixture::new();
    fixture.write(&text(12));
    let manifest = fixture.0.join("session.json");
    let runtime = Runtime::start(
        EditSession::new(fixture.loader()),
        true,
        Some(manifest.clone()),
        || {},
    )
    .unwrap();
    let revision = runtime.snapshot().revision;
    let paths = [manifest.clone(), manifest.clone()];
    let clients: Vec<_> = paths
        .into_iter()
        .enumerate()
        .map(|(index, path)| {
            std::thread::spawn(move || {
                call(
                    &path,
                    Operation::Preview,
                    Some(revision),
                    patch(20 + index as u32),
                )
                .unwrap()
                .ok
            })
        })
        .collect();
    let succeeded = clients
        .into_iter()
        .map(|client| client.join().unwrap())
        .filter(|ok| *ok)
        .count();
    assert_eq!(succeeded, 1);
    drop(runtime);
}

#[test]
fn close_does_not_discard_an_unsaved_preview() {
    let fixture = Fixture::new();
    fixture.write(&text(12));
    let mut session = EditSession::new(fixture.loader());
    session
        .preview(session.snapshot().revision, patch(20))
        .unwrap();
    assert!(session.ready_to_close(session.snapshot().revision).is_err());
    session.revert(session.snapshot().revision).unwrap();
    assert!(session.ready_to_close(session.snapshot().revision).is_ok());
}

#[cfg(windows)]
#[test]
fn a_failed_replacement_preserves_the_old_file_and_cleans_its_staging_file() {
    let fixture = Fixture::new();
    fixture.write(&text(12));
    let mut session = EditSession::new(fixture.loader());
    session
        .preview(session.snapshot().revision, patch(20))
        .unwrap();
    let original_permissions = fs::metadata(fixture.path()).unwrap().permissions();
    let mut permissions = original_permissions.clone();
    permissions.set_readonly(true);
    fs::set_permissions(fixture.path(), permissions.clone()).unwrap();
    let result = session.save(session.snapshot().revision);
    fs::set_permissions(fixture.path(), original_permissions).unwrap();
    assert!(result.is_err());
    assert_eq!(
        schema().parse(&fs::read(fixture.path()).unwrap()).unwrap(),
        document(12)
    );
    assert!(session.snapshot().dirty);
    assert_eq!(fs::read_dir(&fixture.0).unwrap().count(), 1);
}
