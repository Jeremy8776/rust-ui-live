//! Numbered frame files beside a session manifest, written by the runtime worker.
//!
//! Only sessions with a manifest store frames. The newest [`KEEP`] frames are kept so a
//! long session cannot fill the disk; a client diffs a frame against its `previous`.
use crate::frame::{Frame, FrameInfo, FrameMeta, write_png};
use std::{fs, path::PathBuf};

pub(crate) const KEEP: u64 = 32;

pub(crate) struct FrameStore {
    dir: PathBuf,
    next: u64,
    previous: Option<PathBuf>,
}

impl FrameStore {
    /// `session.json` stores frames in `session.frames/`.
    pub(crate) fn beside(manifest: &std::path::Path) -> Result<Self, String> {
        let dir = manifest.with_extension("frames");
        fs::create_dir_all(&dir).map_err(|e| format!("Frame directory: {e}"))?;
        // Continue numbering after a restart so clients can diff across processes.
        let last = fs::read_dir(&dir)
            .map_err(|e| format!("Frame directory: {e}"))?
            .filter_map(|entry| sequence(&entry.ok()?.file_name().to_string_lossy()))
            .max();
        Ok(Self {
            next: last.map_or(1, |seq| seq + 1),
            previous: last.map(|seq| dir.join(format!("frame-{seq:05}.png"))),
            dir,
        })
    }

    pub(crate) fn store(
        &mut self,
        frame: &Frame,
        meta: FrameMeta,
        captured_unix_ms: u128,
    ) -> Result<FrameInfo, String> {
        let seq = self.next;
        let path = self.dir.join(format!("frame-{seq:05}.png"));
        write_png(&path, frame)?;
        self.next += 1;
        if seq > KEEP {
            let old = self.dir.join(format!("frame-{:05}", seq - KEEP));
            let _ = fs::remove_file(old.with_extension("png"));
            let _ = fs::remove_file(old.with_extension("diff.png"));
        }
        let info = FrameInfo {
            seq,
            path: path.clone(),
            previous: self.previous.replace(path),
            width: frame.width,
            height: frame.height,
            pid: std::process::id(),
            captured_unix_ms,
            meta,
        };
        Ok(info)
    }
}

/// `frame-00012.png` is 12; diff images and other files are ignored.
pub(crate) fn sequence(name: &str) -> Option<u64> {
    name.strip_prefix("frame-")?
        .strip_suffix(".png")?
        .parse()
        .ok()
}
