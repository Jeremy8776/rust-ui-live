//! Hot-patch boundaries. This module is `pub` from the crate root, and every function here is
//! `pub`, so each one has the public symbol that dx needs to patch it.
//!
//! Edit any body below, or any function it calls, and save: the running window updates.
use crate::Demo;
use egui::Ui;

rust_ui_live_hot::boundaries! {
    /// The page. The shell calls this once per frame.
    pub fn page(demo: &mut Demo, ui: &mut Ui) {
        ui.heading("UI in a library crate");
        ui.small("Code marker 0");
        ui.separator();
        ui.label("Workspace name");
        ui.text_edit_singleline(&mut demo.name);
        counter(demo, ui);
        ui.separator();
        for index in 1..=4 {
            card(ui, index);
        }
    }

    /// A method as a boundary: take the receiver as the first argument and forward to it.
    pub fn counter(demo: &mut Demo, ui: &mut Ui) {
        demo.counter_row(ui)
    }

    /// A free function as a boundary.
    pub fn card(ui: &mut Ui, index: usize) {
        ui.group(|ui| {
            ui.strong(format!("Card {index:02}"));
            ui.label("Typed text and the counter survive a patch.");
        });
    }
}
