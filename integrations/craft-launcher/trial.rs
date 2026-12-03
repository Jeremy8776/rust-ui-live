#![forbid(unsafe_code)]

use artcraft_launcher_core::protocol::{Backend, Capabilities, Command, Event};
use artcraft_launcher_ui_egui::{
    Host, LauncherUi, Settings, settings::ViewMode, theme::ThemeChoice,
};
use eframe::egui;
use rust_ui_live_core::{Document, EditSession, LiveFile, Property, PropertyKind, Runtime, Schema};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::PathBuf};

// This backend never executes commands or reads a user's installed apps.
struct PreviewBackend;
impl Backend for PreviewBackend {
    fn send(&mut self, _: Command) {}
    fn poll(&mut self) -> Vec<Event> {
        Vec::new()
    }
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            manage_apps: false,
            reveal_label: "Show in folder",
            self_update: false,
            desktop_shortcuts: false,
        }
    }
    fn platform(&self) -> Option<artcraft_launcher_core::Platform> {
        None
    }
    fn now(&self) -> i64 {
        1_796_256_000
    }
}
struct PreviewHost;
impl Host for PreviewHost {}

fn schema() -> Schema {
    let number = |min, max| PropertyKind::Number {
        min,
        max,
        unit: "px".into(),
    };
    let choice = |items: &[&str]| PropertyKind::Choice {
        options: items.iter().map(|s| (*s).into()).collect(),
    };
    let properties = [
        (
            "window_width",
            "Native viewport width",
            number(560.0, 1440.0),
        ),
        (
            "window_height",
            "Native viewport height",
            number(560.0, 1000.0),
        ),
        (
            "text_scale",
            "Launcher's own text scale percentage",
            PropertyKind::Number {
                min: 90.0,
                max: 125.0,
                unit: "%".into(),
            },
        ),
        (
            "theme",
            "Launcher's existing theme tokens",
            choice(&["dark", "light"]),
        ),
        (
            "view",
            "Launcher's existing grid or table",
            choice(&["grid", "table"]),
        ),
        (
            "compact_density",
            "Launcher's existing density setting",
            PropertyKind::Boolean,
        ),
    ]
    .into_iter()
    .map(|(id, description, kind)| Property {
        id: id.into(),
        description: description.into(),
        kind,
    })
    .collect();
    Schema {
        schema_version: 1,
        properties,
    }
}
fn baseline() -> Document {
    Document {
        schema_version: 1,
        values: BTreeMap::from([
            ("window_width".into(), json!(1280)),
            ("window_height".into(), json!(820)),
            ("text_scale".into(), json!(100)),
            ("theme".into(), json!("dark")),
            ("view".into(), json!("grid")),
            ("compact_density".into(), json!(false)),
        ]),
    }
}

struct Trial {
    launcher: LauncherUi,
    runtime: Runtime,
    applied: BTreeMap<String, Value>,
    route: String,
}
impl Trial {
    fn apply(&mut self, ctx: &egui::Context, document: &Document) {
        let values = &document.values;
        let changed = |id: &str| self.applied.get(id) != values.get(id);
        if changed("window_width") || changed("window_height") {
            let width = values
                .get("window_width")
                .and_then(Value::as_f64)
                .unwrap_or(1280.0) as f32;
            let height = values
                .get("window_height")
                .and_then(Value::as_f64)
                .unwrap_or(820.0) as f32;
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(width, height)));
        }
        if changed("theme") {
            self.launcher.settings.theme =
                if values.get("theme").and_then(Value::as_str) == Some("light") {
                    ThemeChoice::Light
                } else {
                    ThemeChoice::Dark
                };
        }
        if changed("view") {
            self.launcher.settings.view =
                if values.get("view").and_then(Value::as_str) == Some("table") {
                    ViewMode::Table
                } else {
                    ViewMode::Grid
                };
        }
        if changed("text_scale") {
            self.launcher.settings.text_scale_pct = Some(
                values
                    .get("text_scale")
                    .and_then(Value::as_f64)
                    .unwrap_or(100.0) as u16,
            );
            self.launcher.attach(ctx);
        }
        if changed("compact_density") {
            self.launcher.settings.compact_density = values
                .get("compact_density")
                .and_then(Value::as_bool)
                .unwrap_or(false);
        }
        self.applied = values.clone();
    }
}
impl eframe::App for Trial {
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        if self.runtime.close_requested() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        let state = self.runtime.snapshot();
        self.apply(ctx, &state.document);
        self.launcher.logic(ctx, &mut PreviewHost);
    }
    fn ui(&mut self, root: &mut egui::Ui, _: &mut eframe::Frame) {
        let state = self.runtime.snapshot();
        // Apply this very snapshot before drawing, so ui_revision identifies the drawn values.
        self.apply(root.ctx(), &state.document);
        self.launcher.ui(root, &mut PreviewHost);
        let inner = root
            .ctx()
            .input(|i| i.viewport().inner_rect.map(|r| [r.width(), r.height()]));
        self.runtime.record_observation(json!({
            "kind": "launcher_ui_layout_pass", "pid": std::process::id(),
            "ui_revision": state.revision, "values": state.document.values,
            "inner_size": inner, "route": self.route,
            "theme": self.launcher.settings.theme, "view": self.launcher.settings.view,
            "text_scale": self.launcher.settings.text_scale_pct,
            "compact_density": self.launcher.settings.compact_density,
            "pinned": self.launcher.settings.pinned,
            "visible_ids": self.launcher.visible_ids_for_test(),
            "backend": "in_memory_no_commands",
        }));
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let mut config = None;
    let mut manifest = None;
    let mut route = "/apps?theme=dark&view=medium".to_owned();
    while let Some(flag) = args.next() {
        let value = args.next().ok_or("option requires a value")?;
        match flag.as_str() {
            "--config" => config = Some(PathBuf::from(value)),
            "--session" => manifest = Some(PathBuf::from(value)),
            "--route" => route = value,
            _ => return Err(format!("Unknown option {flag}").into()),
        }
    }
    let file = LiveFile::new(config.ok_or("--config is required")?, schema(), baseline())
        .map_err(std::io::Error::other)?;
    let manifest = manifest.ok_or("--session is required")?;
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Glow,
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([560.0, 560.0]),
        ..Default::default()
    };
    eframe::run_native(
        "ArtCraft Launcher live UI trial",
        options,
        Box::new(move |cc| {
            artcraft_launcher_ui_egui::framework::install_headless(&cc.egui_ctx);
            let settings = Settings {
                language: "en".into(),
                auto_update: false,
                pinned: vec!["photocraft".into()],
                ..Default::default()
            };
            let mut launcher = LauncherUi::new(&cc.egui_ctx, Box::new(PreviewBackend), settings);
            launcher
                .preview_route(&cc.egui_ctx, &route)
                .map_err(std::io::Error::other)?;
            let ctx = cc.egui_ctx.clone();
            let runtime = Runtime::start(EditSession::new(file), true, Some(manifest), move || {
                ctx.request_repaint()
            })
            .map_err(std::io::Error::other)?;
            Ok(Box::new(Trial {
                launcher,
                runtime,
                applied: BTreeMap::new(),
                route,
            }))
        }),
    )?;
    Ok(())
}
