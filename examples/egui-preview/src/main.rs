mod capture;
mod cards;
mod hotpatch;
mod settings;

mod watcher;

#[cfg(test)]
mod tests;

use eframe::egui;
use rust_ui_live_core::LiveFile;
use rust_ui_live_sample::{Options, status::StatusWriter};
use std::path::PathBuf;
use watcher::Watcher;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let Some(cli) = Options::parse(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("live.json"))
        .map_err(std::io::Error::other)?
    else {
        return Ok(());
    };
    let restored =
        rust_ui_live_sample::restore(cli.restore_path.as_deref()).map_err(std::io::Error::other)?;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([980.0, 720.0])
            .with_min_inner_size([760.0, 520.0]),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "Rust UI Live",
        options,
        Box::new(move |context| {
            let file = LiveFile::new(cli.path.clone(), settings::schema(), settings::baseline())
                .map_err(std::io::Error::other)?;
            let watcher =
                Watcher::start(file, context.egui_ctx.clone(), cli.watch, cli.session_path)
                    .map_err(std::io::Error::other)?;
            hotpatch::connect(context.egui_ctx.clone(), watcher.patch_counter());
            Ok(Box::new(Preview {
                watcher,
                path: cli.path,
                name: restored.name,
                counter: restored.counter,
                quick_actions: restored.quick_actions,
                selected: restored.selected,
                styled_revision: None,
                watch: cli.watch,
                status: cli.status_path.map(StatusWriter::new),
                scroll_id: None,
                scroll_y: restored.scroll_y,
                restore_scroll: Some(restored.scroll_y),
                capture: capture::Capture::default(),
            }))
        }),
    )
    .map_err(Into::into)
}

struct Preview {
    watcher: Watcher,
    path: PathBuf,
    name: String,
    counter: u32,
    quick_actions: bool,
    selected: String,
    styled_revision: Option<u64>,
    watch: bool,
    status: Option<StatusWriter>,
    scroll_id: Option<egui::Id>,
    scroll_y: f32,
    restore_scroll: Option<f32>,
    capture: capture::Capture,
}

impl eframe::App for Preview {
    fn logic(&mut self, context: &egui::Context, _frame: &mut eframe::Frame) {
        if self.watcher.closing() {
            context.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
    fn ui(&mut self, root: &mut egui::Ui, _frame: &mut eframe::Frame) {
        hotpatch::call2(Preview::show, self, root);
    }
}

impl Preview {
    fn show(&mut self, root: &mut egui::Ui) {
        let ctx = root.ctx().clone();
        let state = self.watcher.snapshot();
        let document = &state.document;
        let surface = settings::colour(document, "surface");
        let accent = settings::colour(document, "accent");
        let text = settings::colour(document, "text");
        if self.styled_revision != Some(state.revision) {
            let mut style = (*ctx.global_style()).clone();
            style.spacing.item_spacing.y = settings::number(document, "row_spacing");
            for (kind, font) in &mut style.text_styles {
                font.size = settings::number(document, "font_size")
                    + if *kind == egui::TextStyle::Heading {
                        9.0
                    } else {
                        0.0
                    };
            }
            style.visuals = egui::Visuals::light();
            style.visuals.override_text_color = Some(text);
            style.visuals.selection.bg_fill = accent;
            style.visuals.selection.stroke.color = egui::Color32::WHITE;
            style.visuals.panel_fill = surface;
            ctx.set_global_style(style.clone());
            root.set_style(style);
            self.styled_revision = Some(state.revision);
        }
        egui::Panel::top("header").show(root, |ui| {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.strong("Rust UI Live");
                ui.separator();
                ui.label(if self.watch {
                    rust_ui_live_sample::BUILD_LABEL
                } else {
                    "Manual reload"
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Reload now").clicked() {
                        self.watcher.reload();
                    }
                });
            });
            ui.add_space(8.0);
        });
        egui::Panel::bottom("status").show(root, |ui| {
            ui.horizontal(|ui| {
                ui.label(format!(
                    "Revision {}  |  Process {}",
                    state.revision,
                    std::process::id()
                ));
                ui.label(if state.using_baseline {
                    "Bundled baseline"
                } else {
                    "File loaded"
                });
                if state.dirty {
                    ui.label("Preview, not saved");
                }
                if state.conflict {
                    ui.label("External file changed: revert before saving");
                }
            });
            if let Some(error) = &state.error {
                ui.colored_label(egui::Color32::from_rgb(150, 63, 28), error);
                ui.label("Keeping the last valid layout. Fix the file and save again.");
            }
            if let Some(error) = self.status.as_ref().and_then(StatusWriter::error) {
                ui.label(error);
            }
            ui.small(self.path.display().to_string());
        });
        let sidebar = if document.values["sidebar_visible"]
            .as_bool()
            .expect("validated visibility")
        {
            Some(
                egui::Panel::left("navigation")
                    .resizable(false)
                    .exact_size(settings::number(document, "sidebar_width"))
                    .show(root, |ui| {
                        ui.add_space(16.0);
                        ui.strong("Preferences");
                        for name in ["Workspace", "Appearance", "Shortcuts"] {
                            if ui.selectable_label(self.selected == name, name).clicked() {
                                self.selected = name.into();
                            }
                        }
                        ui.separator();
                        ui.label("Change the file. Keep your place.");
                        ui.small("Colours, spacing, text size and sidebar width are live.");
                    }),
            )
        } else {
            None
        };
        egui::CentralPanel::default().show(root, |ui| {
            ui.add_space(16.0);
            ui.heading(
                document.values["heading"]
                    .as_str()
                    .expect("validated heading"),
            );
            ui.label("Edit live.json in your usual editor and save.");
            ui.small("Code marker 0");
            ui.separator();
            ui.label("Workspace name");
            ui.text_edit_singleline(&mut self.name);
            ui.checkbox(&mut self.quick_actions, "Show quick actions");
            ui.horizontal(|ui| {
                if ui.button("Add one").clicked() {
                    self.counter = self.counter.saturating_add(1);
                }
                ui.label(format!("Counter: {}", self.counter));
            });
            ui.separator();
            let scroll = egui::ScrollArea::vertical()
                .id_salt("sample-content")
                .show(ui, |ui| {
                    let fixture = document.values["fixture"]
                        .as_str()
                        .expect("validated fixture");
                    if fixture != "populated" {
                        ui.label(match fixture {
                            "loading" => "Loading sample content...",
                            "empty" => "No sample settings yet.",
                            _ => "Sample error: nothing was changed.",
                        });
                    }
                    for index in 1..=if fixture == "populated" { 40 } else { 0 } {
                        hotpatch::call2(cards::setting_card, ui, index);
                    }
                });
            if let Some(offset) = self.restore_scroll.take() {
                let mut restored = scroll.state;
                restored.offset.y = offset;
                restored.store(&ctx, scroll.id);
                ctx.request_repaint();
            }
            self.scroll_id = Some(scroll.id);
            self.scroll_y = scroll.state.offset.y;
        });
        let observation = serde_json::json!({
            "schema_version": 1, "framework": "egui", "build_label": rust_ui_live_sample::BUILD_LABEL,
            "pid": std::process::id(), "revision": state.revision, "accepted_revision": state.accepted_revision, "ui_revision": state.revision,
            "observation": "egui_layout_pass", "sidebar_width": sidebar.map_or(0.0, |panel| panel.response.rect.width()),
            "using_baseline": state.using_baseline, "error": state.error,
            "dirty": state.dirty, "conflict": state.conflict, "values": document.values,
            "sample_state": { "name": self.name, "counter": self.counter, "selected": self.selected,
                "quick_actions": self.quick_actions, "scroll_y": self.scroll_y }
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
