use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// The complete candidate. A file never applies only a subset of its values.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Document {
    pub schema_version: u32,
    pub values: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Property {
    pub id: String,
    pub description: String,
    #[serde(flatten)]
    pub kind: PropertyKind,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PropertyKind {
    Number { min: f64, max: f64, unit: String },
    Colour,
    Boolean,
    Text { max_length: usize },
    Choice { options: Vec<String> },
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Schema {
    pub schema_version: u32,
    pub properties: Vec<Property>,
}

impl Schema {
    pub fn parse(&self, bytes: &[u8]) -> Result<Document, String> {
        let document: Document =
            serde_json::from_slice(bytes).map_err(|error| format!("Invalid JSON: {error}"))?;
        self.validate(&document)?;
        Ok(document)
    }

    pub fn validate(&self, document: &Document) -> Result<(), String> {
        if document.schema_version != self.schema_version {
            return Err(format!(
                "Unsupported schema_version {}; expected {}",
                document.schema_version, self.schema_version
            ));
        }
        for id in document.values.keys() {
            if !self.properties.iter().any(|property| &property.id == id) {
                return Err(format!("Unknown property '{id}'; no changes applied"));
            }
        }
        for property in &self.properties {
            let value = document
                .values
                .get(&property.id)
                .ok_or_else(|| format!("Missing property '{}'", property.id))?;
            let valid = match &property.kind {
                PropertyKind::Number { min, max, .. } => value
                    .as_f64()
                    .is_some_and(|number| number.is_finite() && number >= *min && number <= *max),
                PropertyKind::Colour => value.as_str().is_some_and(|colour| {
                    colour.len() == 7
                        && colour.starts_with('#')
                        && colour.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)
                }),
                PropertyKind::Boolean => value.is_boolean(),
                PropertyKind::Text { max_length } => value
                    .as_str()
                    .is_some_and(|text| text.chars().count() <= *max_length),
                PropertyKind::Choice { options } => value
                    .as_str()
                    .is_some_and(|text| options.iter().any(|option| option == text)),
            };
            if !valid {
                return Err(format!(
                    "Invalid value for '{}': {}; expected {}",
                    property.id,
                    value,
                    match &property.kind {
                        PropertyKind::Number { min, max, unit } => {
                            format!("a number from {min} to {max} {unit}")
                        }
                        PropertyKind::Colour => "a colour in #RRGGBB format".to_owned(),
                        PropertyKind::Boolean => "true or false".to_owned(),
                        PropertyKind::Text { max_length } =>
                            format!("text up to {max_length} characters"),
                        PropertyKind::Choice { options } =>
                            format!("one of {}", options.join(", ")),
                    }
                ));
            }
        }
        Ok(())
    }
}
