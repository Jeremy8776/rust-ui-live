use super::*;
use std::{
    fs,
    time::{Duration, Instant},
};

#[test]
fn headless_ui_pass_keeps_sample_state_through_live_edits_and_invalid_saves() {
    let folder = std::env::temp_dir().join(format!("rust-ui-live-layout-{}", std::process::id()));
    fs::create_dir(&folder).unwrap();
    let path = folder.join("live.json");
    fs::write(&path, rust_ui_live_sample::BUNDLED).unwrap();
    let context = egui::Context::default();
    let file = LiveFile::new(path.clone(), settings::schema(), settings::baseline()).unwrap();
    let mut preview = Preview {
        watcher: Watcher::new(file, context.clone(), true),
        path: path.clone(),
        name: "Keep this name".into(),
        counter: 7,
        quick_actions: false,
        selected: "Shortcuts".into(),
        styled_revision: None,
        watch: true,
        status: None,
        scroll_id: None,
        scroll_y: 0.0,
        restore_scroll: None,
        capture: crate::capture::Capture::default(),
    };
    let draw = |preview: &mut Preview| {
        let mut output = context.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(980.0, 720.0),
                )),
                ..Default::default()
            },
            |root| preview.show(root),
        );
        let has_shapes = !output.shapes.is_empty();
        output.textures_delta.clear();
        has_shapes
    };
    assert!(draw(&mut preview));
    let scroll_id = preview.scroll_id.unwrap();
    let mut scroll = egui::scroll_area::State::load(&context, scroll_id).unwrap();
    scroll.offset.y = 250.0;
    scroll.store(&context, scroll_id);
    draw(&mut preview);
    assert!(preview.scroll_y >= 249.0);
    let first_revision = preview.watcher.snapshot().revision;
    let mut changed = settings::baseline();
    changed
        .values
        .insert("sidebar_width".into(), serde_json::json!(200));
    changed
        .values
        .insert("row_spacing".into(), serde_json::json!(22));
    fs::write(&path, serde_json::to_vec(&changed).unwrap()).unwrap();
    wait_until(|| preview.watcher.snapshot().revision > first_revision);
    assert!(draw(&mut preview));
    assert!(preview.scroll_y >= 249.0);
    assert_eq!(preview.name, "Keep this name");
    assert_eq!(preview.counter, 7);
    assert_eq!(preview.selected, "Shortcuts");
    assert!(!preview.quick_actions);
    let accepted = preview.watcher.snapshot().accepted_revision;
    fs::write(&path, "{").unwrap();
    wait_until(|| preview.watcher.snapshot().error.is_some());
    draw(&mut preview);
    assert_eq!(preview.watcher.snapshot().accepted_revision, accepted);
    assert_eq!(preview.watcher.snapshot().document, changed);
    fs::write(&path, rust_ui_live_sample::BUNDLED).unwrap();
    wait_until(|| preview.watcher.snapshot().error.is_none());
    draw(&mut preview);
    drop(preview);
    fs::remove_file(path).unwrap();
    fs::remove_dir(folder).unwrap();
}

fn wait_until(mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(3);
    while !condition() {
        assert!(
            Instant::now() < deadline,
            "live file did not update within 3 seconds"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}
