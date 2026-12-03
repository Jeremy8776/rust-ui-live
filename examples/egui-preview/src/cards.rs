//! Cards shown in the sample's scrolling content.
use eframe::egui::Ui;

/// One numbered setting in the sample's content list.
pub fn setting_card(ui: &mut Ui, index: usize) {
    ui.group(|ui| {
        ui.strong(format!("Setting {index:02}"));
        ui.label("Scroll position and entered text should survive presentation edits.");
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn card_draws_inside_a_frame() {
        let ctx = eframe::egui::Context::default();
        let mut drawn = false;
        let mut output = ctx.run_ui(Default::default(), |ui| {
            super::setting_card(ui, 3);
            drawn = ui.min_rect().height() > 0.0;
        });
        output.textures_delta.clear();
        assert!(drawn);
    }
}
