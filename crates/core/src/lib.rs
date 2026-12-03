//! Framework-independent validation and bounded file reloads.

mod file;
mod schema;

pub use file::{LiveFile, Snapshot};
pub use schema::{Document, Property, PropertyKind, Schema};

#[cfg(test)]
mod tests;
