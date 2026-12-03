//! Reusable components of the egui sample, kept in a library crate.
//!
//! This mirrors how real hosts lay out UI code (PhotoCraft keeps its panels in
//! `photocraft-ui-egui`, a library the app binary calls). The design workbench depends on this
//! crate and `rust-ui-live promote` writes finished designs into it.
pub mod cards;
