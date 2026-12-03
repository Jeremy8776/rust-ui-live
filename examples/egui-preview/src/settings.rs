use rust_ui_live_core::Document;
pub use rust_ui_live_sample::{baseline, schema};
pub fn number(document: &Document, id: &str) -> f32 {
    document.values[id].as_f64().expect("validated number") as f32
}

pub fn colour(document: &Document, id: &str) -> eframe::egui::Color32 {
    let text = document.values[id].as_str().expect("validated colour");
    let component =
        |offset| u8::from_str_radix(&text[offset..offset + 2], 16).expect("validated hex");
    eframe::egui::Color32::from_rgb(component(1), component(3), component(5))
}
