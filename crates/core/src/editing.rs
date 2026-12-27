use crate::{
    Document, LiveFile, Schema, Snapshot,
    file::serialise,
    persistence::{replace_checked, version},
};
use serde_json::Value;
use std::collections::BTreeMap;

pub struct EditSession {
    file: LiveFile,
    revision: u64,
    accepted_revision: u64,
    accepted_document: Document,
    preview: Option<Document>,
    history: Vec<Option<Document>>,
    observed_disk: Option<Vec<u8>>,
    preview_base: Option<Option<Vec<u8>>>,
    conflict: bool,
}

impl EditSession {
    pub fn new(mut file: LiveFile) -> Self {
        file.poll();
        let observed_disk = version(&file.path).ok().flatten();
        Self {
            revision: 1,
            accepted_revision: file.snapshot().accepted_revision,
            accepted_document: file.snapshot().document.clone(),
            file,
            preview: None,
            history: vec![],
            observed_disk,
            preview_base: None,
            conflict: false,
        }
    }

    pub fn schema(&self) -> &Schema {
        &self.file.schema
    }

    /// Moves whenever the session state changes, including through a file poll.
    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }

    pub fn snapshot(&self) -> Snapshot {
        let mut result = self.file.snapshot().clone();
        if let Some(preview) = &self.preview {
            result.document = preview.clone();
        }
        result.revision = self.revision;
        result.accepted_revision = self.accepted_revision;
        result.dirty = self.preview.is_some();
        result.can_undo = !self.history.is_empty() && !self.conflict;
        result.conflict = self.conflict;
        result
    }

    pub fn poll(&mut self) -> bool {
        if !self.file.poll() {
            return false;
        }
        let latest = version(&self.file.path).ok().flatten();
        self.conflict = self
            .preview_base
            .as_ref()
            .is_some_and(|base| base != &latest);
        self.observed_disk = latest;
        self.revision += 1;
        self.track_values();
        true
    }

    pub fn reload(&mut self) {
        self.file.request_reload();
        self.poll();
    }

    fn track_values(&mut self) {
        let document = self
            .preview
            .as_ref()
            .unwrap_or(&self.file.snapshot().document);
        if document != &self.accepted_document {
            self.accepted_document = document.clone();
            self.accepted_revision += 1;
        }
    }

    fn check(&mut self, expected: u64) -> Result<(), String> {
        self.poll();
        if expected != self.revision {
            return Err(format!(
                "Stale revision {expected}; current revision is {}",
                self.revision
            ));
        }
        Ok(())
    }

    pub fn preview(
        &mut self,
        expected: u64,
        changes: BTreeMap<String, Value>,
    ) -> Result<(), String> {
        self.check(expected)?;
        if self.conflict {
            return Err("External edit conflicts with this preview; revert before editing".into());
        }
        let mut candidate = self.snapshot().document;
        candidate.values.extend(changes);
        self.file.schema.validate(&candidate)?;
        if candidate == self.snapshot().document {
            return Ok(());
        }
        // Refuse now rather than at save, when more edits may depend on this one.
        serialise(&candidate)?;
        if self.history.len() == 100 {
            self.history.remove(0);
        }
        self.history.push(self.preview.clone());
        if self.preview_base.is_none() {
            self.preview_base = Some(self.observed_disk.clone());
        }
        self.preview = Some(candidate);
        self.revision += 1;
        self.track_values();
        Ok(())
    }

    pub fn undo(&mut self, expected: u64) -> Result<(), String> {
        self.check(expected)?;
        if self.conflict {
            return Err("External edit conflicts with undo; revert to the file instead".into());
        }
        self.preview = self.history.pop().ok_or("Nothing to undo")?;
        if self.preview.is_none() {
            self.preview_base = None;
        }
        self.revision += 1;
        self.track_values();
        Ok(())
    }

    pub fn revert(&mut self, expected: u64) -> Result<(), String> {
        self.check(expected)?;
        if self.preview.is_some() || self.conflict {
            self.preview = None;
            self.preview_base = None;
            self.history.clear();
            self.conflict = false;
            self.revision += 1;
            self.track_values();
        }
        Ok(())
    }

    pub fn save(&mut self, expected: u64) -> Result<(), String> {
        self.check(expected)?;
        if self.conflict {
            return Err("File changed externally; preview was not saved".into());
        }
        let document = self.preview.as_ref().ok_or("No preview changes to save")?;
        let base = self.preview_base.as_ref().ok_or("Missing preview base")?;
        // An invalid file is often a half-typed hand edit. The preview never included it.
        if let Some(on_disk) = base
            && let Err(error) = self.file.schema.parse(on_disk)
        {
            return Err(format!(
                "The settings file on disk is invalid and saving would overwrite it; preview was not saved. Revert the preview and fix the file first: {error}"
            ));
        }
        let bytes = serialise(document)?;
        replace_checked(&self.file.path, base, &bytes)?;
        self.preview = None;
        self.preview_base = None;
        self.history.clear();
        self.conflict = false;
        self.file.request_reload();
        self.poll();
        Ok(())
    }

    pub fn ready_to_close(&mut self, expected: u64) -> Result<(), String> {
        self.check(expected)?;
        if self.preview.is_some() {
            return Err("Save or revert the preview before closing".into());
        }
        Ok(())
    }
}
