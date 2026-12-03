use rust_ui_live_core::{Document, Property, PropertyKind, Schema};
mod options;
pub mod status;
pub use options::Options;
use serde::{Deserialize, Serialize};

pub const BUILD_LABEL: &str = "Live preview";

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct SampleState {
    pub name: String,
    pub counter: u32,
    pub selected: String,
    pub quick_actions: bool,
    #[serde(default)]
    pub scroll_y: f32,
}

impl Default for SampleState {
    fn default() -> Self {
        Self {
            name: "My workspace".into(),
            counter: 0,
            selected: "Workspace".into(),
            quick_actions: true,
            scroll_y: 0.0,
        }
    }
}

pub fn restore(path: Option<&std::path::Path>) -> Result<SampleState, String> {
    let Some(path) = path else {
        return Ok(SampleState::default());
    };
    if !path.exists() {
        return Ok(SampleState::default());
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    if bytes.len() > 128 * 1024 {
        return Err("State file is too large".into());
    }
    let status: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let state: SampleState = serde_json::from_value(
        status
            .get("sample_state")
            .cloned()
            .ok_or("Missing sample_state")?,
    )
    .map_err(|e| e.to_string())?;
    if state.name.len() > 4096
        || !["Workspace", "Appearance", "Shortcuts"].contains(&state.selected.as_str())
        || !state.scroll_y.is_finite()
        || !(0.0..=10_000_000.0).contains(&state.scroll_y)
    {
        return Err("Invalid sample state".into());
    }
    Ok(state)
}

pub const BUNDLED: &str = include_str!("../defaults.json");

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
    properties.extend([
        Property {
            id: "heading".into(),
            description: "Page heading".into(),
            kind: PropertyKind::Text { max_length: 128 },
        },
        Property {
            id: "sidebar_visible".into(),
            description: "Show the sidebar".into(),
            kind: PropertyKind::Boolean,
        },
        Property {
            id: "fixture".into(),
            description: "Isolated sample content state".into(),
            kind: PropertyKind::Choice {
                options: ["populated", "empty", "loading", "error"]
                    .map(String::from)
                    .to_vec(),
            },
        },
    ]);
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
