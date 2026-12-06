//! The shell of the library-crate sample: window, live session, frame capture and state.
//! Everything drawn comes from the `rust-ui-live-library-ui` crate.
//!
//! The session and capture plumbing is the egui sample's own, included by path so the two
//! samples cannot drift apart.
#[path = "../../egui-preview/src/capture.rs"]
mod capture;
#[allow(dead_code)]
#[path = "../../egui-preview/src/watcher.rs"]
mod watcher;

use eframe::egui;
use rust_ui_live_core::LiveFile;
use rust_ui_live_library_ui::Demo;
use rust_ui_live_sample::{Options, SampleState, status::StatusWriter};
use std::{path::PathBuf, sync::atomic::Ordering};
use watcher::Watcher;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let defaults = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../egui-preview/live.json");
    let Some(cli) = Options::parse(defaults).map_err(std::io::Error::other)? else {
        return Ok(());
    };
    let restored =
        rust_ui_live_sample::restore(cli.restore_path.as_deref()).map_err(std::io::Error::other)?;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([720.0, 560.0]),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "Rust UI Live: library crate",
        options,
        Box::new(move |context| {
            let file = LiveFile::new(
                cli.path.clone(),
                rust_ui_live_sample::schema(),
                rust_ui_live_sample::baseline(),
            )
            .map_err(std::io::Error::other)?;
            let ctx = context.egui_ctx.clone();
            let watcher = Watcher::start(file, ctx.clone(), cli.watch, cli.session_path.clone())
                .map_err(std::io::Error::other)?;
            // The two calls an adopter adds to their shell. Both do nothing in a normal build.
            if let Some(session) = &cli.session_path {
                rust_ui_live_hot::report_boundaries_to(session.with_file_name("boundaries.json"));
            }
            let patches = watcher.patch_counter();
            rust_ui_live_hot::connect(move || {
                patches.fetch_add(1, Ordering::Relaxed);
                ctx.request_repaint();
            });
            Ok(Box::new(Shell {
                watcher,
                demo: Demo {
                    name: restored.name.clone(),
                    counter: restored.counter,
                },
                restored,
                status: cli.status_path.map(StatusWriter::new),
                capture: capture::Capture::default(),
            }))
        }),
    )
    .map_err(Into::into)
}

struct Shell {
    watcher: Watcher,
    demo: Demo,
    restored: SampleState,
    status: Option<StatusWriter>,
    capture: capture::Capture,
}

impl eframe::App for Shell {
    fn logic(&mut self, context: &egui::Context, _frame: &mut eframe::Frame) {
        if self.watcher.closing() {
            context.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn ui(&mut self, root: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = root.ctx().clone();
        let state = self.watcher.snapshot();
        egui::CentralPanel::default().show(root, |ui| {
            rust_ui_live_library_ui::live::page(&mut self.demo, ui);
            rust_ui_live_library_ui::footer(ui);
            for label in rust_ui_live_hot::unpatchable_boundaries() {
                let warning = format!("Cannot hot-patch `{label}`: it has no public symbol.");
                ui.colored_label(egui::Color32::from_rgb(190, 60, 30), warning);
            }
        });
        let sample_state = SampleState {
            name: self.demo.name.clone(),
            counter: self.demo.counter,
            ..self.restored.clone()
        };
        let observation = serde_json::json!({
            "schema_version": 1, "framework": "egui", "build_label": rust_ui_live_sample::BUILD_LABEL,
            "pid": std::process::id(), "revision": state.revision, "accepted_revision": state.accepted_revision,
            "ui_revision": state.revision, "observation": "egui_layout_pass", "sidebar_width": 0.0,
            "using_baseline": state.using_baseline, "error": state.error, "dirty": state.dirty,
            "conflict": state.conflict, "values": state.document.values, "sample_state": sample_state,
        });
        self.watcher.observe(observation.clone());
        self.capture
            .after_draw(&ctx, &self.watcher, state.revision, state.accepted_revision);
        if let Some(status) = &self.status
            && !status.submit(observation)
        {
            ctx.request_repaint_after(std::time::Duration::from_millis(20));
        }
    }
}
