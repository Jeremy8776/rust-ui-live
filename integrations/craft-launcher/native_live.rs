//! Local opt-in development integration: opening this build starts source watching.
use artcraft_launcher_ui_egui::{
    LauncherUi,
    settings::{IconSize, ViewMode},
};
use rust_ui_live_core::{Document, EditSession, LiveFile, Runtime, Schema};
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

fn source_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Preserve native hit testing while eframe restores the saved window geometry.
/// The shared runtime's first-frame monitor fit can otherwise maximise a snapped window.
pub fn before_ui(ctx: &egui::Context, frame: &eframe::Frame) {
    #[cfg(windows)]
    craft_ui::runtime::windows::route_root(ctx, || {
        craft_window::native::NativeWindow::of_handle(frame)
    });
    #[cfg(not(windows))]
    let _ = (ctx, frame);
}

pub fn settings_path() -> PathBuf {
    source_root().join(".local/live-ui-profile/app.ron")
}

pub fn bootstrap() -> Result<bool, String> {
    // Native helper/CLI modes retain their own argument handling. The supervised
    // child carries --ui-live-session and must not start a second supervisor.
    if std::env::args_os().len() > 1 {
        return Ok(false);
    }
    let tool = std::env::var_os("RUST_UI_LIVE_CLI")
        .or_else(|| option_env!("RUST_UI_LIVE_CLI").map(Into::into))
        .map(PathBuf::from)
        .ok_or("Set RUST_UI_LIVE_CLI when building this development variant")?;
    if !tool.is_file() {
        return Err("The configured live-development runner is missing".into());
    }
    let root = source_root().canonicalize().map_err(|e| e.to_string())?;
    let suffix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    let run = root
        .join(".local/live-ui-runs")
        .join(format!("{suffix}-{}", std::process::id()));
    fs::create_dir_all(&run).map_err(|e| e.to_string())?;
    let log = File::create(run.join("runner.log")).map_err(|e| e.to_string())?;
    let mut command = Command::new(&tool);
    command.env("RUST_UI_LIVE_CLI", &tool);
    command
        .current_dir(&root)
        .args(["dev", "--restart-only", "--manifest-path"])
        .arg(root.join("Cargo.toml"))
        .args([
            "--package",
            "artcraft-launcher",
            "--features",
            "live-ui",
            "--run-dir",
        ])
        .arg(&run)
        .arg("--watch")
        .arg(root.join("crates/ui-egui/src"))
        .arg("--watch")
        .arg(root.join("apps/artcraft-launcher/src"))
        .args(["--", "--ui-live-session", "{session}"])
        .stdout(Stdio::from(log.try_clone().map_err(|e| e.to_string())?))
        .stderr(Stdio::from(log));
    if let Some(target) = option_env!("RUST_UI_LIVE_TARGET_DIR") {
        command
            .env("CARGO_TARGET_DIR", target)
            .env("RUST_UI_LIVE_TARGET_DIR", target);
    }
    if let Some(catalog) = option_env!("ARTCRAFT_CATALOG_DIR") {
        command.env("ARTCRAFT_CATALOG_DIR", catalog);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let child = command
        .spawn()
        .map_err(|e| format!("Cannot start live development: {e}"))?;
    let info = serde_json::json!({"source":root,"run":run,"runner_pid":child.id(),"mode":"native app; source rebuild/restart"});
    fs::write(
        root.join(".local/live-ui-last-session.json"),
        serde_json::to_vec_pretty(&info).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok(true)
}

pub struct LiveSession {
    runtime: Runtime,
    path: PathBuf,
    previous_view: Option<(ViewMode, IconSize)>,
}

impl LiveSession {
    pub fn start(ctx: &egui::Context) -> Result<Option<Self>, String> {
        let mut args = std::env::args_os().skip(1);
        let mut path = None;
        while let Some(arg) = args.next() {
            if arg == "--ui-live-session" {
                path = args.next().map(PathBuf::from);
                break;
            }
        }
        let Some(path) = path else {
            return Ok(None);
        };
        let parent = path.parent().ok_or("Session has no directory")?;
        let config = parent.join("host.json");
        let baseline = Document {
            schema_version: 1,
            values: BTreeMap::new(),
        };
        if !config.exists() {
            let mut file = OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&config)
                .map_err(|e| e.to_string())?;
            file.write_all(&serde_json::to_vec(&baseline).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        }
        let file = LiveFile::new(
            config,
            Schema {
                schema_version: 1,
                properties: vec![],
            },
            baseline,
        )?;
        let ctx = ctx.clone();
        let runtime = Runtime::start(
            EditSession::new(file),
            false,
            Some(path.clone()),
            move || ctx.request_repaint(),
        )?;
        eprintln!(
            "live-ui registered native launcher pid={}",
            std::process::id()
        );
        Ok(Some(Self {
            runtime,
            path,
            previous_view: None,
        }))
    }

    pub fn closing(&self) -> bool {
        self.runtime.close_requested()
    }

    pub fn observe(&mut self, ui: &LauncherUi, ctx: &egui::Context) {
        let view = (ui.settings.view, ui.settings.icon_size);
        if self.previous_view != Some(view) {
            eprintln!(
                "live-ui view pid={} mode={:?} size={:?}",
                std::process::id(),
                view.0,
                view.1
            );
            self.previous_view = Some(view);
        }
        let window = ctx.input(|input| {
            let viewport = input.viewport();
            let bounds = |rect: egui::Rect| [rect.min.x, rect.min.y, rect.width(), rect.height()];
            serde_json::json!({
                "inner_rect":viewport.inner_rect.map(bounds),
                "outer_rect":viewport.outer_rect.map(bounds),
                "maximized":viewport.maximized,"fullscreen":viewport.fullscreen,
                "native_pixels_per_point":viewport.native_pixels_per_point
            })
        });
        self.runtime.record_observation(serde_json::json!({
            "kind":"native_launcher_ui_pass","pid":std::process::id(),
            "version":env!("CARGO_PKG_VERSION"),"view":view.0,"icon_size":view.1,"window":window,
            "source":source_root(),"viewport":[ctx.content_rect().width(),ctx.content_rect().height()],
            "capabilities":{"source_rebuild":true,"runtime_properties":false,"code_patching":false}
        }));
    }
}

impl Drop for LiveSession {
    fn drop(&mut self) {
        // A runner-requested Close is a rebuild, while a user's ordinary close
        // ends the watch session instead of being mistaken for a crashed app.
        if !self.runtime.close_requested()
            && let Some(parent) = self.path.parent()
            && let Err(error) = fs::write(parent.join("stop"), b"Native development window closed")
        {
            log::error!("could not stop live watcher: {error}");
        }
    }
}
