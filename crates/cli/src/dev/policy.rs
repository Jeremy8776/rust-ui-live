//! Conservative eligibility checks. This is not a proof of arbitrary Rust patch safety.
use quote::ToTokens;
use std::{collections::BTreeMap, fs, path::PathBuf};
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

/// The changed files, if every change is a body-only edit inside one of the qualified
/// source `roots`.
pub fn patchable(
    before: &Sources,
    after: &Sources,
    roots: &[PathBuf],
) -> Result<Vec<PathBuf>, String> {
    let changed = changes(before, after);
    if changed.is_empty() {
        return Ok(changed);
    }
    for path in &changed {
        if !roots.iter().any(|root| path.starts_with(root))
            || path.extension().is_none_or(|e| e != "rs")
        {
            return Err(format!(
                "{} is outside the qualified Rust source",
                path.display()
            ));
        }
        let old = before.get(path).ok_or("A source file was added")?;
        let new = after.get(path).ok_or("A source file was removed")?;
        if shape(old)? != shape(new)? {
            return Err(format!(
                "Types, signatures, imports or declarations changed in {}",
                path.display()
            ));
        }
    }
    Ok(changed)
}

fn shape(bytes: &[u8]) -> Result<String, String> {
    let text = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
    let mut file =
        syn::parse_file(text).map_err(|e| format!("Rust is incomplete or invalid: {e}"))?;
    let mut visitor = Shape { nested_item: false };
    visitor.visit_file_mut(&mut file);
    if visitor.nested_item {
        return Err("Local item declarations need a rebuild".into());
    }
    Ok(file.to_token_stream().to_string())
}

struct Shape {
    nested_item: bool,
}
impl Shape {
    fn body(&mut self, block: &mut syn::Block) {
        struct LocalItems(bool);
        impl VisitMut for LocalItems {
            fn visit_stmt_mut(&mut self, stmt: &mut syn::Stmt) {
                if matches!(stmt, syn::Stmt::Item(_)) {
                    self.0 = true;
                }
                visit_mut::visit_stmt_mut(self, stmt);
            }
        }
        let mut local = LocalItems(false);
        local.visit_block_mut(block);
        self.nested_item |= local.0;
        block.stmts.clear();
    }
}
impl VisitMut for Shape {
    fn visit_item_fn_mut(&mut self, item: &mut syn::ItemFn) {
        self.body(&mut item.block);
    }
    fn visit_impl_item_fn_mut(&mut self, item: &mut syn::ImplItemFn) {
        self.body(&mut item.block);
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
            && let Ok(mut functions) = syn::parse2::<syn::File>(item.mac.tokens.clone())
        {
            self.visit_file_mut(&mut functions);
            item.mac.tokens = functions.to_token_stream();
        }
    }
    fn visit_trait_item_fn_mut(&mut self, item: &mut syn::TraitItemFn) {
        if let Some(block) = &mut item.default {
            self.body(block);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn can_patch(old: &str, new: &str) -> bool {
        let path = PathBuf::from("src/ui.rs");
        patchable(
            &BTreeMap::from([(path.clone(), old.as_bytes().to_vec())]),
            &BTreeMap::from([(path, new.as_bytes().to_vec())]),
            &[PathBuf::from("src")],
        )
        .is_ok()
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
        assert!(!can_patch(old, "incomplete Rust {"));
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
    fn changes_outside_the_roots_added_files_and_removed_files_skip_patching() {
        let old = BTreeMap::from([(PathBuf::from("lib/ui.rs"), b"fn draw() {}".to_vec())]);
        let new = BTreeMap::from([(
            PathBuf::from("lib/ui.rs"),
            b"fn draw() { draw_button(); }".to_vec(),
        )]);
        let (app, library) = (PathBuf::from("src"), PathBuf::from("lib"));
        assert!(patchable(&old, &new, std::slice::from_ref(&app)).is_err());
        // A library crate's source can be a qualified root beside the binary's.
        assert!(patchable(&old, &new, &[app, library.clone()]).is_ok());
        assert!(patchable(&BTreeMap::new(), &new, std::slice::from_ref(&library)).is_err());
        assert!(patchable(&old, &BTreeMap::new(), &[library]).is_err());
    }
}
