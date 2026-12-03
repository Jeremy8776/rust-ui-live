mod settings;
mod status;
mod watcher;

#[cfg(test)]
mod tests;

use eframe::egui;
use rust_ui_live_core::LiveFile;
use status::StatusWriter;
use std::path::PathBuf;
use watcher::Watcher;

fn main() -> eframe::Result {
    let mut path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("live.json");
    let mut watch = true;
    let mut status_path = None;
    let mut args = std::env::args().skip(1);
    while let Some(argument) = args.next() {
        match argument.as_str() {
            "--describe" => {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&settings::schema()).unwrap()
                );
                return Ok(());
            }
            "--config" => {
                path = args
                    .next()
                    .map(PathBuf::from)
                    .unwrap_or_else(|| usage_error("--config needs a path"));
            }
            "--no-watch" => watch = false,
            "--status-file" => {
                status_path = Some(
                    args.next()
                        .map(PathBuf::from)
                        .unwrap_or_else(|| usage_error("--status-file needs a path")),
                );
            }
            "--help" | "-h" => {
                println!(
                    "Rust UI Live\n\n--config PATH       Settings file (default: example live.json)\n--describe          Print supported properties as JSON\n--status-file PATH  Write accepted/UI-pass status as JSON\n--no-watch          Load once; changes require Reload now\n\nSave live.json to update the running window. Rust source edits still require a build."
                );
                return Ok(());
            }
            _ => usage_error(&format!("Unknown argument: {argument}")),
        }
    }
    if status_path
        .as_ref()
        .is_some_and(|status| std::path::absolute(status).ok() == std::path::absolute(&path).ok())
    {
        usage_error("Settings and status output must be different files");
    }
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
            let file = LiveFile::new(path.clone(), settings::schema(), settings::baseline())
                .map_err(std::io::Error::other)?;
            Ok(Box::new(Preview {
                watcher: Watcher::new(file, context.egui_ctx.clone(), watch),
                path,
                name: "My workspace".into(),
                counter: 0,
                quick_actions: true,
                selected: "Workspace",
                styled_revision: None,
                watch,
                status: status_path.map(StatusWriter::new),
                scroll_id: None,
                scroll_y: 0.0,
            }))
        }),
    )
}

fn usage_error(message: &str) -> ! {
    eprintln!("{message}\nUse --help for options.");
    std::process::exit(2)
}

struct Preview {
    watcher: Watcher,
    path: PathBuf,
    name: String,
    counter: u32,
    quick_actions: bool,
    selected: &'static str,
    styled_revision: Option<u64>,
    watch: bool,
    status: Option<StatusWriter>,
    scroll_id: Option<egui::Id>,
    scroll_y: f32,
}

impl eframe::App for Preview {
    fn ui(&mut self, root: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.show(root);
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
                    "Live preview"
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
        let sidebar = egui::Panel::left("navigation")
            .resizable(false)
            .exact_size(settings::number(document, "sidebar_width"))
            .show(root, |ui| {
                ui.add_space(16.0);
                ui.strong("Preferences");
                for name in ["Workspace", "Appearance", "Shortcuts"] {
                    if ui.selectable_label(self.selected == name, name).clicked() {
                        self.selected = name;
                    }
                }
                ui.separator();
                ui.label("Change the file. Keep your place.");
                ui.small("Colours, spacing, text size and sidebar width are live.");
            });
        egui::CentralPanel::default().show(root, |ui| {
            ui.add_space(16.0);
            ui.heading(format!("{} preferences", self.selected));
            ui.label("Edit live.json in your usual editor and save.");
            ui.separator();
            ui.label("Workspace name");
            ui.text_edit_singleline(&mut self.name);
            ui.checkbox(&mut self.quick_actions, "Show quick actions");
            ui.horizontal(|ui| {
                if ui.button("Add one").clicked() { self.counter = self.counter.saturating_add(1); }
                ui.label(format!("Counter: {}", self.counter));
            });
            ui.separator();
            let scroll = egui::ScrollArea::vertical().id_salt("sample-content").show(ui, |ui| {
                for index in 1..=40 {
                    ui.group(|ui| {
                        ui.strong(format!("Setting {index:02}"));
                        ui.label("Scroll position and entered text should survive presentation edits.");
                    });
                }
            });
            self.scroll_id = Some(scroll.id);
            self.scroll_y = scroll.state.offset.y;
        });
        if let Some(status) = &mut self.status {
            status.submit(
                serde_json::json!({
                    "schema_version": 1,
                    "pid": std::process::id(),
                    "accepted_revision": state.revision,
                    "ui_revision": state.revision,
                    "observation": "egui_layout_pass",
                    "sidebar_width": sidebar.response.rect.width(),
                    "using_baseline": state.using_baseline,
                    "error": state.error,
                    "values": document.values,
                    "sample_state": {
                        "name": self.name, "counter": self.counter,
                        "selected": self.selected, "quick_actions": self.quick_actions,
                        "scroll_y": self.scroll_y
                    }
                }),
                &ctx,
            );
        }
    }
}
