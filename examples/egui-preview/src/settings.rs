use rust_ui_live_core::{Document, Property, PropertyKind, Schema};

pub const BUNDLED: &str = include_str!("../live.json");

pub fn schema() -> Schema {
    let mut properties = vec![];
    for (id, description) in [
        ("surface", "Panel background colour"),
        ("accent", "Selection and action colour"),
        ("text", "Foreground text colour"),
    ] {
        properties.push(Property {
            id: id.into(),
            description: description.into(),
            kind: PropertyKind::Colour,
        });
    }
    for (id, description, min, max) in [
        ("row_spacing", "Space between rows", 4.0, 36.0),
        ("font_size", "Body text size", 12.0, 24.0),
        ("sidebar_width", "Sidebar width", 180.0, 360.0),
    ] {
        properties.push(Property {
            id: id.into(),
            description: description.into(),
            kind: PropertyKind::Number {
                min,
                max,
                unit: "logical points".into(),
            },
        });
    }
    Schema {
        schema_version: 1,
        properties,
    }
}

pub fn baseline() -> Document {
    schema()
        .parse(BUNDLED.as_bytes())
        .expect("the bundled settings must be valid")
}

pub fn number(document: &Document, id: &str) -> f32 {
    document.values[id].as_f64().expect("validated number") as f32
}

pub fn colour(document: &Document, id: &str) -> eframe::egui::Color32 {
    let text = document.values[id].as_str().expect("validated colour");
    let component =
        |offset| u8::from_str_radix(&text[offset..offset + 2], 16).expect("validated hex");
    eframe::egui::Color32::from_rgb(component(1), component(3), component(5))
}
