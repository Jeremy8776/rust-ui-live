// target: examples/egui-widgets/src/cards.rs :: setting_card
//! Design for the sample's setting card. Edit `setting_card` below while the workbench runs.
use eframe::egui::Ui;

/// One numbered setting in the sample's content list.
pub fn setting_card(ui: &mut Ui, index: usize) {
    ui.group(|ui| {
        ui.strong(format!("Setting {index:02}"));
        ui.label("Scroll position and entered text should survive presentation edits.");
    });
}

/// Sample data: the same three cards for the draft and the target.
pub fn sample(ui: &mut Ui) {
    for index in 1..=3 {
        setting_card(ui, index);
    }
}

pub fn target_sample(ui: &mut Ui) {
    for index in 1..=3 {
        rust_ui_live_egui_widgets::cards::setting_card(ui, index);
    }
}
