use eframe::egui;
use rust_ui_live_core::{EditSession, LiveFile, Runtime, Snapshot};
use std::path::PathBuf;

pub struct Watcher(Runtime);
impl Watcher {
    #[cfg(test)]
    pub fn new(file: LiveFile, ctx: egui::Context, watch: bool) -> Self {
        Self::start(file, ctx, watch, None).expect("file-only runtime")
    }
    pub fn start(
        file: LiveFile,
        ctx: egui::Context,
        watch: bool,
        session: Option<PathBuf>,
    ) -> Result<Self, String> {
        Runtime::start(EditSession::new(file), watch, session, move || {
            ctx.request_repaint()
        })
        .map(Self)
    }
    pub fn snapshot(&self) -> Snapshot {
        self.0.snapshot()
    }
    pub fn reload(&self) {
        self.0.reload();
    }
    pub fn observe(&self, value: serde_json::Value) {
        self.0.record_observation(value);
    }
    pub fn closing(&self) -> bool {
        self.0.close_requested()
    }
}
