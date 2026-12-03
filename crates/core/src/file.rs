use crate::{Document, Schema};
use std::{fs::File, io::Read, path::PathBuf};

const MAX_BYTES: u64 = 128 * 1024;

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub document: Document,
    /// Increases only when a different valid set of values is accepted.
    pub revision: u64,
    pub error: Option<String>,
    /// True until an external document has been accepted at least once.
    pub using_baseline: bool,
}

pub struct LiveFile {
    path: PathBuf,
    schema: Schema,
    snapshot: Snapshot,
    last_attempt: Option<Result<Vec<u8>, String>>,
}

impl LiveFile {
    pub fn new(path: PathBuf, schema: Schema, baseline: Document) -> Result<Self, String> {
        schema.validate(&baseline)?;
        Ok(Self {
            path,
            schema,
            snapshot: Snapshot {
                document: baseline,
                revision: 0,
                error: None,
                using_baseline: true,
            },
            last_attempt: None,
        })
    }

    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    /// Perform bounded local I/O. Call this from a worker, not a render callback.
    /// Returns true when status or accepted values may have changed.
    pub fn poll(&mut self) -> bool {
        let attempt = read_bounded(&self.path);
        if self.last_attempt.as_ref() == Some(&attempt) {
            return false;
        }
        self.last_attempt = Some(attempt.clone());
        match attempt.and_then(|bytes| self.schema.parse(&bytes)) {
            Ok(document) => {
                if self.snapshot.using_baseline || document != self.snapshot.document {
                    self.snapshot.revision += 1;
                    self.snapshot.document = document;
                }
                self.snapshot.using_baseline = false;
                self.snapshot.error = None;
            }
            Err(error) => self.snapshot.error = Some(error),
        }
        true
    }

    pub fn request_reload(&mut self) {
        self.last_attempt = None;
    }
}

fn read_bounded(path: &std::path::Path) -> Result<Vec<u8>, String> {
    let file = File::open(path).map_err(|error| format!("Cannot read settings: {error}"))?;
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("Cannot read settings: {error}"))?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("Settings file exceeds the 128 KiB limit".to_owned());
    }
    Ok(bytes)
}
