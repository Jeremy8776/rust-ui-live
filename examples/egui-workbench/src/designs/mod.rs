//! Registry of designs. Each design file holds a draft function and a `// target:` line that
//! names where `rust-ui-live promote` puts it. Each entry draws the draft and the real target
//! with the same sample data, so a promoted design can be compared pixel for pixel.
pub mod setting_card;

use eframe::egui::Ui;

pub struct Design {
    pub name: &'static str,
    /// The workbench copy being edited live.
    pub draft: fn(&mut Ui),
    /// The function at the design's target, called from the real library.
    pub target: fn(&mut Ui),
}

pub const ALL: &[Design] = &[Design {
    name: "setting_card",
    draft: setting_card::sample,
    target: setting_card::target_sample,
}];

pub fn find(name: &str) -> Option<&'static Design> {
    ALL.iter().find(|d| d.name == name)
}
