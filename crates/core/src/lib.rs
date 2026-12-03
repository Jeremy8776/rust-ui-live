//! Framework-independent validation and bounded file reloads.

mod editing;
mod file;
pub mod frame;
mod frames;
mod persistence;
mod protocol;
mod runtime;
mod schema;

pub use editing::EditSession;
pub use file::{LiveFile, Snapshot};
pub use frame::{Frame, FrameDiff, FrameInfo, FrameMeta};
pub use protocol::{Operation, Request, Response, SessionInfo, call};
pub use runtime::Runtime;
pub use schema::{Document, Property, PropertyKind, Schema};

#[cfg(test)]
mod frame_tests;
#[cfg(test)]
mod tests;
