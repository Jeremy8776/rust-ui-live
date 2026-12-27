use crate::{Document, LiveFile, Property, PropertyKind, Schema};
use serde_json::json;
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "rust-ui-live-test-{}-{}",
            std::process::id(),
            NEXT_ID.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn path(&self) -> PathBuf {
        self.0.join("live.json")
    }
    fn write(&self, text: &str) {
        fs::write(self.path(), text).unwrap();
    }
    fn loader(&self) -> LiveFile {
        LiveFile::new(self.path(), schema(), document(12)).unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        // Sessions with a manifest also leave a frame directory here.
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn schema() -> Schema {
    Schema {
        schema_version: 1,
        properties: vec![
            Property {
                id: "spacing".into(),
                description: "Row gap".into(),
                kind: PropertyKind::Number {
                    min: 0.0,
                    max: 48.0,
                    unit: "pt".into(),
                },
            },
            Property {
                id: "surface".into(),
                description: "Background".into(),
                kind: PropertyKind::Colour,
            },
        ],
    }
}

fn document(spacing: u32) -> Document {
    serde_json::from_value(
        json!({"schema_version": 1, "values": {"spacing": spacing, "surface": "#F6F5F1"}}),
    )
    .unwrap()
}

fn text(spacing: u32) -> String {
    serde_json::to_string(&document(spacing)).unwrap()
}

#[test]
fn invalid_candidates_cannot_partially_replace_the_last_valid_document() {
    let fixture = Fixture::new();
    let mut live = fixture.loader();
    fixture.write(&text(20));
    assert!(live.poll());
    let revision = live.snapshot().revision;
    for candidate in [
        "{",
        r#"{"schema_version": 2, "values": {}}"#,
        r##"{"schema_version":1,"values":{"spacing":30,"surface":"bad"}}"##,
        r##"{"schema_version":1,"values":{"spacing":99,"surface":"#FFFFFF"}}"##,
        r##"{"schema_version":1,"values":{"spacing":"12","surface":"#FFFFFF"}}"##,
        r##"{"schema_version":1,"values":{"spacing":10,"surface":"#FFFFFF","typo":1}}"##,
        r#"{"schema_version":1,"values":{"spacing":10}}"#,
        r##"{"schema_version":1,"values":{"spacing":10,"surface":"#FFFFFF"},"typo":1}"##,
    ] {
        fixture.write(candidate);
        assert!(live.poll());
        assert!(live.snapshot().error.is_some(), "{candidate}");
        assert_eq!(live.snapshot().document, document(20));
        assert_eq!(live.snapshot().revision, revision);
    }
}

#[test]
fn missing_startup_file_and_deletion_preserve_values_and_recover() {
    let fixture = Fixture::new();
    let mut live = fixture.loader();
    assert!(live.poll());
    assert!(live.snapshot().using_baseline);
    assert!(live.snapshot().error.is_some());
    assert!(!fixture.path().exists());
    fixture.write(&text(24));
    live.poll();
    assert!(!live.snapshot().using_baseline);
    let revision = live.snapshot().revision;
    fs::remove_file(fixture.path()).unwrap();
    live.poll();
    assert_eq!(live.snapshot().document, document(24));
    assert!(live.snapshot().error.is_some());
    fixture.write(&text(24));
    live.poll();
    assert!(live.snapshot().error.is_none());
    assert_eq!(live.snapshot().revision, revision);
}

#[test]
fn formatting_and_repeated_polls_do_not_advance_the_revision() {
    let fixture = Fixture::new();
    let mut live = fixture.loader();
    fixture.write(&text(24));
    live.poll();
    let revision = live.snapshot().revision;
    assert!(!live.poll());
    fixture.write(&serde_json::to_string_pretty(&document(24)).unwrap());
    assert!(live.poll());
    assert_eq!(live.snapshot().revision, revision);
    live.request_reload();
    assert!(live.poll());
    assert_eq!(live.snapshot().revision, revision);
}

#[test]
fn invalid_partial_save_recovers_on_valid_replacement() {
    let fixture = Fixture::new();
    let mut live = fixture.loader();
    fixture.write(&text(18));
    live.poll();
    fixture.write("{\"schema_version\":");
    live.poll();
    assert!(live.snapshot().error.is_some());
    let replacement = fixture.0.join("replacement.json");
    fs::write(&replacement, text(28)).unwrap();
    fs::remove_file(fixture.path()).unwrap();
    fs::rename(replacement, fixture.path()).unwrap();
    live.poll();
    assert_eq!(live.snapshot().document, document(28));
    assert!(live.snapshot().error.is_none());
}

#[test]
fn oversized_files_are_rejected_and_a_later_small_file_recovers() {
    let fixture = Fixture::new();
    let mut live = fixture.loader();
    fixture.write(&" ".repeat(128 * 1024 + 1));
    live.poll();
    assert!(live.snapshot().error.as_ref().unwrap().contains("128 KiB"));
    assert_eq!(live.snapshot().document, document(12));
    fixture.write(&text(30));
    live.poll();
    assert_eq!(live.snapshot().document, document(30));
}

#[test]
fn an_invalid_bundled_baseline_is_not_silently_accepted() {
    let fixture = Fixture::new();
    assert!(LiveFile::new(fixture.path(), schema(), document(99)).is_err());
}

#[path = "editing_tests.rs"]
mod editing;
#[path = "runtime_tests.rs"]
mod runtime;

fn property(id: &str, kind: PropertyKind) -> Property {
    Property {
        id: id.into(),
        description: String::new(),
        kind,
    }
}

/// One `title` text property, for sizes that the ordinary fixture cannot reach.
fn text_schema(max_length: usize) -> Schema {
    Schema {
        schema_version: 1,
        properties: vec![property("title", PropertyKind::Text { max_length })],
    }
}

fn titled(title: &str) -> Document {
    serde_json::from_value(json!({"schema_version": 1, "values": {"title": title}})).unwrap()
}

#[test]
fn a_schema_mistake_is_refused_and_names_its_property() {
    let number = |min, max| PropertyKind::Number {
        min,
        max,
        unit: String::new(),
    };
    let fixture = Fixture::new();
    for (value, properties) in [
        (
            json!(1),
            vec![
                property("bad", number(0.0, 2.0)),
                property("bad", number(0.0, 2.0)),
            ],
        ),
        (json!(1), vec![property("bad", number(0.0, f64::INFINITY))]),
        (json!(1), vec![property("bad", number(f64::NAN, 2.0))]),
        (json!(1), vec![property("bad", number(2.0, 0.0))]),
        (
            json!("a"),
            vec![property("bad", PropertyKind::Choice { options: vec![] })],
        ),
    ] {
        let schema = Schema {
            schema_version: 1,
            properties,
        };
        let baseline =
            serde_json::from_value(json!({"schema_version": 1, "values": {"bad": value}})).unwrap();
        let error = LiveFile::new(fixture.path(), schema, baseline)
            .err()
            .expect("the schema is invalid");
        assert!(
            error.contains("Invalid schema") && error.contains("'bad'"),
            "{error}"
        );
    }
}

#[test]
fn errors_quote_only_a_short_part_of_a_long_value() {
    let long = "é".repeat(100_000);
    let schema = text_schema(4);
    let error = schema.validate(&titled(&long)).unwrap_err();
    assert!(error.len() < 400, "{} bytes", error.len());
    assert!(error.contains("'title'") && error.contains("up to 4 characters"));

    let mut unknown = titled("ok");
    unknown.values.insert(long.clone(), json!(1));
    assert!(schema.validate(&unknown).unwrap_err().len() < 400);

    let field = format!("{{\"{long}\": 1}}");
    let error = schema.parse(field.as_bytes()).unwrap_err();
    assert!(error.len() < 600, "{} bytes", error.len());
    assert!(error.contains("line 1"), "{error}");
}

#[test]
fn typed_text_boolean_and_choice_fields_reject_invalid_values() {
    let schema = Schema {
        schema_version: 1,
        properties: vec![
            Property {
                id: "title".into(),
                description: String::new(),
                kind: PropertyKind::Text { max_length: 4 },
            },
            Property {
                id: "visible".into(),
                description: String::new(),
                kind: PropertyKind::Boolean,
            },
            Property {
                id: "fixture".into(),
                description: String::new(),
                kind: PropertyKind::Choice {
                    options: vec!["empty".into(), "full".into()],
                },
            },
        ],
    };
    let valid: Document = serde_json::from_value(
        json!({"schema_version":1,"values":{"title":"Test","visible":true,"fixture":"empty"}}),
    )
    .unwrap();
    assert!(schema.validate(&valid).is_ok());
    for (id, value) in [
        ("title", json!("Too long")),
        ("visible", json!("false")),
        ("fixture", json!("missing")),
    ] {
        let mut invalid = valid.clone();
        invalid.values.insert(id.into(), value);
        assert!(schema.validate(&invalid).is_err());
    }
}
