//! The sample's whole UI, in a library crate, as in an application that keeps its shell and
//! its drawing code apart.
//!
//! [`live`] holds the hot-patch boundaries. [`footer`] is a counter-example that is kept on
//! purpose: its boundary is a private function, so edits under it never reach the screen, and
//! the startup check reports it.
use egui::Ui;

pub mod live;

/// State the shell owns and the UI edits. It stays in memory across patches.
pub struct Demo {
    pub name: String,
    pub counter: u32,
}

impl Demo {
    fn counter_row(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if ui.button("Add one").clicked() {
                self.counter = self.counter.saturating_add(1);
            }
            ui.label(format!("Counter: {}", self.counter));
        });
    }
}

/// Draws the footer through a boundary that cannot be patched. Do not copy this.
pub fn footer(ui: &mut Ui) {
    rust_ui_live_hot::call(
        "rust_ui_live_library_ui::footer_body (private on purpose)",
        footer_body as fn(&mut Ui),
        (ui,),
    );
}

fn footer_body(ui: &mut Ui) {
    ui.separator();
    ui.small("Footer marker 0: a private boundary, so this line needs a restart to change.");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_draws_and_keeps_the_shell_state() {
        let ctx = egui::Context::default();
        let mut demo = Demo {
            name: "Mine".into(),
            counter: 4,
        };
        let mut height = 0.0;
        let mut output = ctx.run_ui(Default::default(), |ui| {
            live::page(&mut demo, ui);
            footer(ui);
            height = ui.min_rect().height();
        });
        output.textures_delta.clear();
        assert!(height > 100.0);
        assert_eq!((demo.name.as_str(), demo.counter), ("Mine", 4));
    }
}
