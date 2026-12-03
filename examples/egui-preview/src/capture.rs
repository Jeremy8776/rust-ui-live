//! Frame capture for the egui sample.
//!
//! After drawing, ask eframe for a screenshot of that same painted frame when the app starts,
//! a new presentation revision is accepted, a code patch was applied, or a client asked.
//! eframe delivers the pixels as an input event on the following frame, which is handed to
//! the runtime for storage. Only sessions with a manifest store frames.
use crate::watcher::Watcher;
use eframe::egui;
use rust_ui_live_core::{Frame, FrameMeta};

#[derive(Default)]
pub struct Capture {
    started: bool,
    accepted: u64,
    patch: u64,
}

impl Capture {
    pub fn after_draw(
        &mut self,
        ctx: &egui::Context,
        watcher: &Watcher,
        revision: u64,
        accepted: u64,
    ) {
        ctx.input(|input| {
            for event in &input.raw.events {
                if let egui::Event::Screenshot {
                    image, user_data, ..
                } = event
                    && let Some(meta) = user_data
                        .data
                        .as_ref()
                        .and_then(|d| d.downcast_ref::<FrameMeta>())
                    && let Ok(frame) = Frame::new(
                        image.size[0] as u32,
                        image.size[1] as u32,
                        image.as_raw().to_vec(),
                    )
                {
                    watcher.record_frame(frame, meta.clone());
                }
            }
        });
        let patch = watcher.code_patches();
        let reason = if !self.started {
            "startup"
        } else if watcher.take_capture_request() {
            "request"
        } else if patch != self.patch {
            "patch"
        } else if accepted != self.accepted {
            "revision"
        } else {
            return;
        };
        (self.started, self.accepted, self.patch) = (true, accepted, patch);
        let meta = FrameMeta {
            ui_revision: revision,
            patch,
            reason: reason.into(),
        };
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::new(meta)));
        // The pixels arrive as an event on the next frame.
        ctx.request_repaint();
    }
}
