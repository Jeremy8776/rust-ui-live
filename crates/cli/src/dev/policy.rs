//! Conservative eligibility checks. This is not a proof of arbitrary Rust patch safety.
use super::events::shown;
use quote::ToTokens;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};
use syn::visit_mut::{self, VisitMut};

pub type Sources = BTreeMap<PathBuf, Vec<u8>>;

pub fn read(paths: impl Iterator<Item = PathBuf>) -> Result<Sources, String> {
    paths
        .map(|path| {
            fs::read(&path)
                .map(|bytes| (path, bytes))
                .map_err(|e| e.to_string())
        })
        .collect()
}

pub fn changes(before: &Sources, after: &Sources) -> Vec<PathBuf> {
    before
        .keys()
        .chain(after.keys())
        .filter(|p| before.get(*p) != after.get(*p))
        .cloned()
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// What to do with a saved change while a patch session runs.
#[derive(Debug)]
pub enum Verdict {
    /// Every change is a body-only edit inside a qualified source root.
    Patch(Vec<PathBuf>),
    /// Only comments or spacing changed in the qualified source. dx builds nothing for this,
    /// so there would be no patch to wait for.
    Unchanged,
    /// Valid, but it needs a rebuild and restart.
    Ineligible(String),
    /// Not Rust yet, usually a half-finished save. Nothing could be built from it.
    Invalid(String),
}

/// Judges the whole save: one invalid file means waiting, whatever else changed.
pub fn classify(before: &Sources, after: &Sources, roots: &[PathBuf]) -> Verdict {
    let changed = changes(before, after);
    let mut ineligible = None;
    let mut same_code = true;
    for path in &changed {
        let qualified = roots.iter().any(|root| path.starts_with(root));
        match examine(before.get(path), after.get(path), path, qualified) {
            Ok(same) => same_code &= same,
            Err(Refusal::Invalid(reason)) => {
                return Verdict::Invalid(format!("{}{reason}", shown(path)));
            }
            Err(Refusal::Ineligible(reason)) => {
                ineligible.get_or_insert_with(|| format!("{}: {reason}", shown(path)));
            }
        }
    }
    match ineligible {
        Some(reason) => Verdict::Ineligible(reason),
        None if same_code => Verdict::Unchanged,
        None => Verdict::Patch(changed),
    }
}

enum Refusal {
    /// Starts with `:LINE:COLUMN: ` or `: `, to follow the path.
    Invalid(String),
    Ineligible(&'static str),
}

/// `Ok(true)` if the code is the same and only comments or spacing changed.
fn examine(
    old: Option<&Vec<u8>>,
    new: Option<&Vec<u8>>,
    path: &Path,
    qualified: bool,
) -> Result<bool, Refusal> {
    let new = new.ok_or(Refusal::Ineligible("the file was removed"))?;
    if path.extension().is_none_or(|e| e != "rs") {
        return Err(Refusal::Ineligible("not Rust source"));
    }
    let old = old.map(|bytes| shape(bytes));
    let new = match shape(new) {
        Ok(shape) => shape,
        // Outside the qualified roots, a file that never parsed is not this build's source
        // (a test fixture or template), so it must not hold up every later save.
        Err(error) if qualified || matches!(old, Some(Ok(_))) => {
            return Err(Refusal::Invalid(error));
        }
        Err(_) => return Err(Refusal::Ineligible("outside the qualified Rust source")),
    };
    let old = match old {
        None => return Err(Refusal::Ineligible("the file was added")),
        Some(Err(_)) => {
            return Err(Refusal::Ineligible(
                "the earlier version was not valid Rust",
            ));
        }
        Some(Ok(shape)) => shape,
    };
    if let (None, Some(error)) = (old.opaque, new.opaque) {
        return Err(Refusal::Invalid(error));
    }
    if !qualified {
        return Err(Refusal::Ineligible("outside the qualified Rust source"));
    }
    if old.code == new.code {
        return Ok(true);
    }
    if old.nested_items != new.nested_items {
        return Err(Refusal::Ineligible(
            "an item declared inside a function changed",
        ));
    }
    if old.tokens != new.tokens {
        return Err(Refusal::Ineligible(
            "types, signatures, imports, const functions or declarations changed",
        ));
    }
    Ok(false)
}

struct FileShape {
    /// The whole file without comments and spacing. Doc comments are code.
    code: String,
    /// The file's declarations, with function bodies emptied. A `const fn` keeps its body: its
    /// result can decide an array length or another part of a type's layout, and state made with
    /// the old layout must not be read with the new one.
    tokens: String,
    /// Every item declared inside a function, in order. An unchanged one is as safe to patch
    /// around as an unchanged item outside it.
    nested_items: Vec<String>,
    /// Why a `boundaries!` block could not be read as functions.
    opaque: Option<String>,
}

fn shape(bytes: &[u8]) -> Result<FileShape, String> {
    let text = std::str::from_utf8(bytes).map_err(|e| format!(": {e}"))?;
    let mut file = syn::parse_file(text).map_err(located)?;
    let code = file.to_token_stream().to_string();
    let mut visitor = Shape {
        nested_items: Vec::new(),
        opaque: None,
    };
    visitor.visit_file_mut(&mut file);
    Ok(FileShape {
        code,
        tokens: file.to_token_stream().to_string(),
        nested_items: visitor.nested_items,
        opaque: visitor.opaque,
    })
}

/// `:LINE:COLUMN: message`, which editors and terminals link when it follows a path.
fn located(error: syn::Error) -> String {
    let start = error.span().start();
    format!(":{}:{}: {error}", start.line, start.column + 1)
}

struct Shape {
    nested_items: Vec<String>,
    opaque: Option<String>,
}
impl Shape {
    fn body(&mut self, block: &mut syn::Block) {
        struct LocalItems<'a>(&'a mut Vec<String>);
        impl VisitMut for LocalItems<'_> {
            fn visit_stmt_mut(&mut self, stmt: &mut syn::Stmt) {
                match stmt {
                    // The whole item, bodies included, so there is no need to look inside it.
                    syn::Stmt::Item(item) => self.0.push(item.to_token_stream().to_string()),
                    _ => visit_mut::visit_stmt_mut(self, stmt),
                }
            }
        }
        LocalItems(&mut self.nested_items).visit_block_mut(block);
        block.stmts.clear();
    }
}
impl VisitMut for Shape {
    fn visit_item_fn_mut(&mut self, item: &mut syn::ItemFn) {
        if item.sig.constness.is_none() {
            self.body(&mut item.block);
        }
    }
    fn visit_impl_item_fn_mut(&mut self, item: &mut syn::ImplItemFn) {
        if item.sig.constness.is_none() {
            self.body(&mut item.block);
        }
    }
    /// `rust_ui_live_hot::boundaries! { pub fn ... }` holds ordinary functions, so a body-only
    /// edit inside it is as patchable as one outside. Any other macro stays opaque: a change
    /// to its tokens counts as a declaration change.
    fn visit_item_macro_mut(&mut self, item: &mut syn::ItemMacro) {
        if item
            .mac
            .path
            .segments
            .last()
            .is_some_and(|s| s.ident == "boundaries")
        {
            match syn::parse2::<syn::File>(item.mac.tokens.clone()) {
                Ok(mut functions) => {
                    self.visit_file_mut(&mut functions);
                    item.mac.tokens = functions.to_token_stream();
                }
                Err(error) => self.opaque = Some(located(error)),
            }
        }
    }
    fn visit_trait_item_fn_mut(&mut self, item: &mut syn::TraitItemFn) {
        if item.sig.constness.is_none()
            && let Some(block) = &mut item.default
        {
            self.body(block);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sources(files: &[(&str, &str)]) -> Sources {
        files
            .iter()
            .map(|(path, text)| (PathBuf::from(path), text.as_bytes().to_vec()))
            .collect()
    }
    fn judge(old: &[(&str, &str)], new: &[(&str, &str)]) -> Verdict {
        classify(&sources(old), &sources(new), &[PathBuf::from("src")])
    }
    fn can_patch(old: &str, new: &str) -> bool {
        matches!(
            judge(&[("src/ui.rs", old)], &[("src/ui.rs", new)]),
            Verdict::Patch(_)
        )
    }
    #[test]
    fn drawing_and_click_logic_can_change_but_layout_and_signatures_cannot() {
        let old = "struct App { count: u32 } impl App { fn draw(&mut self) { self.count += 1; } }";
        assert!(can_patch(old, &old.replace("+= 1", "+= 2")));
        assert!(!can_patch(
            old,
            &old.replace("count: u32", "count: u32, search: String")
        ));
        assert!(!can_patch(
            old,
            &old.replace("&mut self", "&mut self, width: f32")
        ));
        assert!(!can_patch(
            old,
            &old.replace("self.count += 1;", "struct NewState { text: String }")
        ));
    }
    #[test]
    fn bodies_inside_a_boundaries_block_can_change_but_its_signatures_cannot() {
        let old = "rust_ui_live_hot::boundaries! { pub fn page(ui: &mut Ui) { ui.label(\"a\"); } }";
        assert!(can_patch(old, &old.replace("\"a\"", "\"b\"")));
        assert!(!can_patch(
            old,
            &old.replace("ui: &mut Ui", "ui: &mut Ui, wide: bool")
        ));
        assert!(!can_patch(
            old,
            &old.replace("ui.label(\"a\");", "struct Local;")
        ));
        // Another macro's tokens are not understood, so any change to them needs a rebuild.
        let other = "widgets! { pub fn page(ui: &mut Ui) { ui.label(\"a\"); } }";
        assert!(!can_patch(other, &other.replace("\"a\"", "\"b\"")));
    }

    #[test]
    fn an_item_inside_a_function_blocks_a_patch_only_when_it_changes() {
        let old = "fn draw() { const GAP: f32 = 4.0; fn row(n: u32) { cell(n); } label(1); }";
        assert!(can_patch(old, &old.replace("label(1)", "label(2)")));
        for (from, to) in [
            ("4.0", "8.0"),
            ("n: u32", "n: u64"),
            ("cell(n)", "cell(n + 1)"),
            ("const GAP: f32 = 4.0;", ""),
            ("label(1);", "label(1); struct New;"),
        ] {
            assert!(!can_patch(old, &old.replace(from, to)), "{from} -> {to}");
        }
    }

    #[test]
    fn a_const_function_body_blocks_a_patch_only_when_it_changes() {
        for place in [
            "const fn cells() -> usize { 3 } struct Grid([u8; cells()]);",
            "impl Grid { const fn cells() -> usize { 3 } }",
            "trait Grid { const fn cells() -> usize { 3 } }",
            "mod grid { pub const unsafe fn cells() -> usize { 3 } }",
            "boundaries! { pub const fn cells() -> usize { 3 } }",
        ] {
            let old = format!("{place} fn draw() {{ label(1); }}");
            assert!(
                can_patch(&old, &old.replace("label(1)", "label(2)")),
                "{place}"
            );
            let resized = old.replace("{ 3 }", "{ 4 }");
            assert!(
                matches!(
                    judge(&[("src/ui.rs", &old)], &[("src/ui.rs", &resized)]),
                    Verdict::Ineligible(_)
                ),
                "{place}"
            );
        }
    }

    #[test]
    fn a_comment_only_edit_is_not_a_patch_unless_code_changed_too() {
        let old = "/// Doc.\nfn draw() { struct Local; boundaries! { pub fn a() { b(1); } } }";
        let noted = old
            .replace("struct", "// note\n    struct")
            .replace("b(1);", "\n  /* why */ b(1);\n");
        let unchanged = |new: &str| {
            matches!(
                judge(&[("src/ui.rs", old)], &[("src/ui.rs", new)]),
                Verdict::Unchanged
            )
        };
        assert!(unchanged(&noted));
        assert!(!unchanged(&noted.replace("b(1)", "b(2)")));
        assert!(!unchanged(&old.replace("/// Doc.", "/// Other.")));
        let (one, two) = ("fn a() { b(1); }", "fn c() { d(1); }");
        let both = judge(
            &[("src/a.rs", one), ("src/c.rs", two)],
            &[
                ("src/a.rs", "fn a() { b(1); } // note"),
                ("src/c.rs", "fn c() { d(2); }"),
            ],
        );
        assert!(matches!(both, Verdict::Patch(files) if files.len() == 2));
    }

    #[test]
    fn a_half_finished_save_waits_and_a_valid_ineligible_edit_does_not() {
        let old = ("src/ui.rs", "fn draw() {\n    label(1);\n}\n");
        for (broken, line) in [
            ("fn draw() {\n    let x = ;\n}\n", "ui.rs:2:13: "),
            ("fn draw() {\n    label(;\n}\n", "ui.rs:"),
        ] {
            let Verdict::Invalid(reason) = judge(&[old], &[("src/ui.rs", broken)]) else {
                panic!("{broken} is not valid Rust");
            };
            assert!(reason.contains(line), "{reason}");
        }
        assert!(matches!(
            judge(
                &[old],
                &[("src/ui.rs", "fn draw(wide: bool) { label(1); }")]
            ),
            Verdict::Ineligible(_)
        ));
        // One invalid file holds back the whole save, even beside an ineligible edit.
        assert!(matches!(
            judge(
                &[("Cargo.toml", "a"), old],
                &[("Cargo.toml", "b"), ("src/ui.rs", "fn draw() {")]
            ),
            Verdict::Invalid(_)
        ));
        // The same inside a boundaries block, whose tokens balance but are not functions yet.
        let block = "boundaries! { pub fn page() { label(1); } }";
        assert!(matches!(
            judge(
                &[("src/ui.rs", block)],
                &[("src/ui.rs", &block.replace("label(1)", "let x ="))]
            ),
            Verdict::Invalid(_)
        ));
    }

    #[test]
    fn a_file_that_never_parsed_outside_the_roots_does_not_hold_up_later_saves() {
        assert!(matches!(
            judge(
                &[("tests/fixture.rs", "not {{ rust")],
                &[("tests/fixture.rs", "not {{ rust either")]
            ),
            Verdict::Ineligible(_)
        ));
        // A real source file outside the roots does wait: no build could succeed.
        assert!(matches!(
            judge(
                &[("core/lib.rs", "fn a() {}")],
                &[("core/lib.rs", "fn a() {")]
            ),
            Verdict::Invalid(_)
        ));
    }

    #[test]
    fn changes_outside_the_roots_added_files_and_removed_files_skip_patching() {
        let old = sources(&[("lib/ui.rs", "fn draw() {}")]);
        let new = sources(&[("lib/ui.rs", "fn draw() { draw_button(); }")]);
        let (app, library) = (PathBuf::from("src"), PathBuf::from("lib"));
        let patches = |before: &Sources, after: &Sources, roots: &[PathBuf]| {
            matches!(classify(before, after, roots), Verdict::Patch(_))
        };
        assert!(!patches(&old, &new, std::slice::from_ref(&app)));
        // A library crate's source can be a qualified root beside the binary's.
        assert!(patches(&old, &new, &[app, library.clone()]));
        assert!(!patches(
            &Sources::new(),
            &new,
            std::slice::from_ref(&library)
        ));
        assert!(!patches(&old, &Sources::new(), &[library]));
    }
}
