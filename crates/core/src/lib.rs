//! Framework-independent validation and bounded file reloads.

mod editing;
mod file;
mod persistence;
mod protocol;
mod runtime;
mod schema;

pub use editing::EditSession;
pub use file::{LiveFile, Snapshot};
pub use protocol::{Operation, Request, Response, SessionInfo, call};
pub use runtime::Runtime;
pub use schema::{Document, Property, PropertyKind, Schema};

#[cfg(test)]
mod tests;
