use super::*;

const TARGET: &str = "use egui::Ui;\n\n/// Old docs.\npub fn card(ui: &mut Ui) {\n    ui.label(\"old\");\n}\n\npub fn other() {}\n";

#[test]
fn reads_the_target_line() {
    let design = "// target: examples/w/src/cards.rs :: card\n//! Docs\n";
    assert_eq!(
        target(design).unwrap(),
        Target {
            path: "examples/w/src/cards.rs".into(),
            function: "card".into()
        }
    );
    assert!(target("// nothing here\n").is_err());
    assert!(target("// target: a.rs :: not valid\n").is_err());
    assert_eq!(target("// target: a\\b.rs :: f\n").unwrap().path, "a/b.rs");
}

#[test]
fn ignores_braces_in_strings_comments_and_chars() {
    let src = "fn card() {\n    let a = \"}\"; // }\n    /* { /* } */ */\n    let c = '}';\n    let r = r#\"}\"#;\n    let e = '\\'';\n    fn_lt::<'static>();\n}\nfn after() {}\n";
    let item = find_fn(src, "card").unwrap();
    assert_eq!(&src[item.end - 1..item.end], "}");
    assert!(src[item.end..].starts_with("\nfn after"));
}

#[test]
fn finds_docs_attributes_and_rejects_ambiguity() {
    let src = "/// Docs.\n#[inline]\npub(crate) fn card() {}\n";
    let item = find_fn(src, "card").unwrap();
    assert_eq!(item.start, 0);
    assert_eq!(&src[item.line..item.keyword], "pub(crate) ");
    assert!(find_fn("fn card() {}\nfn card() {}\n", "card").is_err());
    assert!(
        find_fn("impl X { fn card() {} }\n", "card")
            .unwrap_err()
            .contains("module-level")
    );
    assert!(find_fn("fn cards() {}\n", "card").is_err());
    assert!(
        find_fn("fn card();\n", "card")
            .unwrap_err()
            .contains("no body")
    );
    // A mention in a string or comment is not a definition.
    assert!(find_fn("// fn card() {}\nconst S: &str = \"fn card\";\n", "card").is_err());
}

#[test]
fn splice_keeps_target_visibility_and_takes_design_body() {
    let design = "// target: x.rs :: card\nuse egui::Ui;\n\n/// New docs.\npub(crate) fn card(ui: &mut Ui) {\n    ui.strong(\"new\");\n}\n";
    let out = splice(design, TARGET, "card").unwrap();
    assert_eq!(
        out,
        "use egui::Ui;\n\n/// New docs.\npub fn card(ui: &mut Ui) {\n    ui.strong(\"new\");\n}\n\npub fn other() {}\n"
    );
}

#[test]
fn splice_keeps_target_docs_when_design_has_none() {
    let design = "fn card(ui: &mut Ui) { ui.strong(\"new\"); }\n";
    let out = splice(design, TARGET, "card").unwrap();
    assert!(out.contains("/// Old docs.\npub fn card(ui: &mut Ui) { ui.strong(\"new\"); }\n"));
}
