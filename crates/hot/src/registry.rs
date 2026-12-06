//! The list of boundaries this process has called, written as a small JSON report.
//!
//! Each boundary's address is looked up among the executable's PDB public symbols, the same
//! table dx patches from. A boundary without a stable public symbol there cannot be patched.
//! `rust-ui-live boundaries` prints the report.
//!
//! Invariants:
//! - A label is recorded once, with the first address seen. After a patch, patched code names
//!   functions inside the patch library, and those addresses say nothing about the executable,
//!   so nothing is recorded once a patch has been applied.
//! - The report is replaced whole (write to a temporary file, then rename), so a reader never
//!   sees half a file.
use crate::pdb::Publics;
use std::{fmt::Write as _, path::PathBuf};

/// Whether dx can remap a boundary. `Unchecked` covers every case where the PDB could not
/// answer; it is never reported as a failure.
#[derive(Clone, Debug, PartialEq)]
pub enum Verdict {
    Unchecked,
    /// Holds the public symbol found at the boundary's address.
    Patchable(String),
    /// Holds the reason, in words an adopter can act on.
    Unpatchable(&'static str),
}

pub const NO_SYMBOL: &str = "it has no public symbol (internal linkage)";
pub const UNSTABLE_NAME: &str = "its symbol name changes between builds (a `.llvm.` suffix)";

/// Looks a loaded address up among the executable's public symbols. `main_address` is where
/// `main` is loaded; with `main`'s RVA it gives the load base.
pub fn judge(publics: &Publics, main_address: u64, address: u64) -> Verdict {
    let Some(rva) = publics.main().and_then(|main| {
        let base = main_address.checked_sub(u64::from(main))?;
        u32::try_from(address.checked_sub(base)?).ok()
    }) else {
        return Verdict::Unchecked;
    };
    let names = publics.at(rva);
    match names.iter().find(|name| !name.contains(".llvm.")) {
        Some(name) => Verdict::Patchable(name.clone()),
        None if names.is_empty() => Verdict::Unpatchable(NO_SYMBOL),
        None => Verdict::Unpatchable(UNSTABLE_NAME),
    }
}

pub struct Entry {
    pub label: &'static str,
    pub address: u64,
    pub verdict: Verdict,
}

pub struct Registry {
    entries: Vec<Entry>,
    patched: bool,
    report: Option<PathBuf>,
    /// `None` while the PDB is loading; then the symbols, or why there are none.
    symbols: Option<Result<Publics, String>>,
    main_address: u64,
}

impl Registry {
    pub const fn new() -> Self {
        Self {
            entries: Vec::new(),
            patched: false,
            report: None,
            symbols: None,
            main_address: 0,
        }
    }

    /// Records a boundary. Returns true when the list changed.
    pub fn seen(&mut self, label: &'static str, address: u64) -> bool {
        if self.patched || self.entries.iter().any(|entry| entry.label == label) {
            return false;
        }
        let verdict = match &self.symbols {
            Some(Ok(publics)) => judge(publics, self.main_address, address),
            _ => Verdict::Unchecked,
        };
        self.entries.push(Entry {
            label,
            address,
            verdict,
        });
        true
    }

    /// Stores the PDB result and judges every boundary recorded while it was loading.
    pub fn symbols_loaded(&mut self, symbols: Result<Publics, String>, main_address: u64) {
        self.main_address = main_address;
        if let Ok(publics) = &symbols {
            for entry in &mut self.entries {
                entry.verdict = judge(publics, main_address, entry.address);
            }
        }
        self.symbols = Some(symbols);
    }

    pub fn patched(&mut self) {
        self.patched = true;
    }

    pub fn report_to(&mut self, path: PathBuf) {
        self.report = Some(path);
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// The report for `rust-ui-live boundaries`.
    pub fn json(&self, exe: &str, pid: u32) -> String {
        let check = match &self.symbols {
            None => "loading".to_owned(),
            Some(Ok(_)) => "ready".to_owned(),
            Some(Err(reason)) => format!("unavailable: {reason}"),
        };
        let mut out = format!(
            "{{\"schema_version\":1,\"pid\":{pid},\"exe\":{},\"check\":{},\"boundaries\":[",
            quoted(exe),
            quoted(&check)
        );
        for (index, entry) in self.entries.iter().enumerate() {
            let (status, detail) = match &entry.verdict {
                Verdict::Unchecked => ("unchecked", ""),
                Verdict::Patchable(symbol) => ("patchable", symbol.as_str()),
                Verdict::Unpatchable(reason) => ("unpatchable", *reason),
            };
            let comma = if index == 0 { "" } else { "," };
            let _ = write!(
                out,
                "{comma}{{\"label\":{},\"status\":\"{status}\",\"detail\":{}}}",
                quoted(entry.label),
                quoted(detail)
            );
        }
        out.push_str("]}");
        out
    }

    /// Replaces the report file, if one was asked for. Errors are returned, never panicked on:
    /// a missing report must not take the app down.
    pub fn write(&self, exe: &str, pid: u32) -> std::io::Result<()> {
        let Some(path) = &self.report else {
            return Ok(());
        };
        let temporary = path.with_extension("json.tmp");
        std::fs::write(&temporary, self.json(exe, pid))?;
        std::fs::rename(temporary, path)
    }
}

fn quoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `main` at RVA 0x1000, an exported boundary at 0x2000, a promoted private one at 0x3000.
    fn publics() -> Publics {
        let mut publics = Publics::default();
        publics.insert(0x1000, "main".into());
        publics.insert(
            0x2000,
            "_ZN2ui4live8exported4page17h0123456789abcdefE".into(),
        );
        publics.insert(
            0x3000,
            "_ZN2ui6footer17h0123456789abcdefE.llvm.123456".into(),
        );
        publics
    }
    const BASE: u64 = 0x7ff6_0000_0000;
    const MAIN: u64 = BASE + 0x1000;

    #[test]
    fn a_boundary_is_patchable_only_with_a_stable_public_symbol_at_its_address() {
        let publics = publics();
        assert!(
            matches!(judge(&publics, MAIN, BASE + 0x2000), Verdict::Patchable(name) if name.contains("exported"))
        );
        assert_eq!(
            judge(&publics, MAIN, BASE + 0x2004),
            Verdict::Unpatchable(NO_SYMBOL)
        );
        assert_eq!(
            judge(&publics, MAIN, BASE + 0x3000),
            Verdict::Unpatchable(UNSTABLE_NAME)
        );
        // Outside the executable (a patch library, or another module): no claim either way.
        assert_eq!(judge(&publics, MAIN, 0x1000), Verdict::Unchecked);
        assert_eq!(judge(&publics, MAIN, BASE + (1 << 40)), Verdict::Unchecked);
        assert_eq!(
            judge(&Publics::default(), MAIN, BASE + 0x2000),
            Verdict::Unchecked
        );
    }

    #[test]
    fn a_label_keeps_its_first_address_and_nothing_is_added_after_a_patch() {
        let mut registry = Registry::new();
        assert!(registry.seen("ui::page", 100));
        assert!(!registry.seen("ui::page", 900));
        registry.patched();
        assert!(!registry.seen("ui::late", 200));
        assert_eq!(registry.entries().len(), 1);
        assert_eq!(registry.entries()[0].address, 100);
    }

    #[test]
    fn boundaries_are_judged_whether_they_arrive_before_or_after_the_symbols() {
        let mut registry = Registry::new();
        registry.seen("ui::early_private", BASE + 0x2004);
        assert_eq!(registry.entries()[0].verdict, Verdict::Unchecked);
        registry.symbols_loaded(Ok(publics()), MAIN);
        registry.seen("ui::late_exported", BASE + 0x2000);
        assert_eq!(
            registry.entries()[0].verdict,
            Verdict::Unpatchable(NO_SYMBOL)
        );
        assert!(matches!(
            registry.entries()[1].verdict,
            Verdict::Patchable(_)
        ));
        let report = registry.json("C:\\apps\\demo.exe", 42);
        assert!(report.starts_with(
            "{\"schema_version\":1,\"pid\":42,\"exe\":\"C:\\\\apps\\\\demo.exe\",\"check\":\"ready\",\"boundaries\":[{\"label\":\"ui::early_private\",\"status\":\"unpatchable\",\"detail\":\"it has no public symbol (internal linkage)\"},{\"label\":\"ui::late_exported\",\"status\":\"patchable\""
        ));
    }

    #[test]
    fn a_missing_pdb_leaves_boundaries_unchecked_and_says_why() {
        let mut registry = Registry::new();
        registry.seen("ui::\"odd\"", 7);
        registry.symbols_loaded(Err("no PDB".into()), 0);
        assert_eq!(
            registry.json("demo", 1),
            "{\"schema_version\":1,\"pid\":1,\"exe\":\"demo\",\"check\":\"unavailable: no PDB\",\"boundaries\":[{\"label\":\"ui::\\\"odd\\\"\",\"status\":\"unchecked\",\"detail\":\"\"}]}"
        );
    }

    #[test]
    fn the_report_file_is_replaced_whole() {
        let path =
            std::env::temp_dir().join(format!("rust-ui-live-hot-{}.json", std::process::id()));
        let mut registry = Registry::new();
        registry
            .write("demo", 1)
            .expect("no report path is not an error");
        registry.report_to(path.clone());
        registry.seen("ui::page", 5);
        registry.write("demo", 1).unwrap();
        registry.seen("ui::card", 6);
        registry.write("demo", 1).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(text, registry.json("demo", 1));
        assert!(!path.with_extension("json.tmp").exists());
    }
}
