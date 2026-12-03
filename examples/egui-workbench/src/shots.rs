//! Frame capture for the workbench.
//!
//! Live: capture once fonts have loaded, then after every applied code patch. Frames are
//! numbered `frame-NNNNN.png` in the frames folder, numbering continues across restarts, the
//! newest 32 are kept, and each is diffed against the one before.
//! Snapshot: capture the draft, then the target, then close the window.
//! eframe hands a requested screenshot back as an event on a later frame.
use eframe::egui;
use rust_ui_live_core::frame::{Frame, diff, diff_image, read_png, write_png};
use std::path::{Path, PathBuf};

const KEEP: u64 = 32;
/// Frames drawn before the first capture, so fonts and layout have settled.
const SETTLE: u32 = 3;
/// A snapshot that has not finished after this many frames has failed.
const SNAPSHOT_LIMIT: u32 = 600;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shot {
    Draft,
    Target,
}

enum Mode {
    Live {
        dir: PathBuf,
        seq: u64,
        previous: Option<Frame>,
        captured_patch: Option<u64>,
    },
    Snapshot {
        dir: PathBuf,
        stage: Shot,
    },
}

pub struct Shots {
    mode: Mode,
    drawn: u32,
    pending: bool,
}

impl Shots {
    pub fn live(dir: PathBuf) -> Result<Self, String> {
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let seq = latest_seq(&dir)?;
        let previous = (seq > 0)
            .then(|| read_png(&frame_path(&dir, seq)).ok())
            .flatten();
        Ok(Self::new(Mode::Live {
            dir,
            seq,
            previous,
            captured_patch: None,
        }))
    }

    pub fn snapshot(dir: PathBuf) -> Self {
        Self::new(Mode::Snapshot {
            dir,
            stage: Shot::Draft,
        })
    }

    fn new(mode: Mode) -> Self {
        Self {
            mode,
            drawn: 0,
            pending: false,
        }
    }

    /// Which function to draw this frame.
    pub fn stage(&self) -> Shot {
        match self.mode {
            Mode::Snapshot { stage, .. } => stage,
            Mode::Live { .. } => Shot::Draft,
        }
    }

    pub fn after_draw(&mut self, ctx: &egui::Context, patch: u64) -> Result<(), String> {
        for frame in received(ctx) {
            self.pending = false;
            self.store(ctx, frame)?;
        }
        self.drawn = self.drawn.saturating_add(1);
        let wanted = match &self.mode {
            Mode::Live { captured_patch, .. } => *captured_patch != Some(patch),
            Mode::Snapshot { .. } => {
                if self.drawn > SNAPSHOT_LIMIT {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    return Err("snapshot timed out".into());
                }
                true
            }
        };
        if wanted && !self.pending && self.drawn >= SETTLE {
            if let Mode::Live { captured_patch, .. } = &mut self.mode {
                *captured_patch = Some(patch);
            }
            self.pending = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::new(
                ShotTag,
            )));
        }
        if wanted || self.pending {
            ctx.request_repaint();
        }
        Ok(())
    }

    fn store(&mut self, ctx: &egui::Context, frame: Frame) -> Result<(), String> {
        match &mut self.mode {
            Mode::Live {
                dir, seq, previous, ..
            } => {
                *seq += 1;
                let path = frame_path(dir, *seq);
                write_png(&path, &frame)?;
                let mut line = format!("frame {}: {}", *seq, path.display());
                if let Some(before) = previous.as_ref() {
                    let change = diff(before, &frame);
                    line += &format!(", {} changed pixels", change.changed_pixels);
                    if let Some(b) = change.bounds {
                        line += &format!(" in [{}, {}, {}, {}]", b[0], b[1], b[2], b[3]);
                    }
                    if change.changed_pixels > 0
                        && let Some(image) = diff_image(before, &frame)
                    {
                        write_png(&path.with_extension("diff.png"), &image)?;
                    }
                }
                println!("{line}");
                if *seq > KEEP {
                    let old = frame_path(dir, *seq - KEEP);
                    let _ = std::fs::remove_file(old.with_extension("diff.png"));
                    let _ = std::fs::remove_file(old);
                }
                *previous = Some(frame);
            }
            Mode::Snapshot { dir, stage } => {
                std::fs::create_dir_all(&*dir).map_err(|e| format!("{}: {e}", dir.display()))?;
                let name = if *stage == Shot::Draft {
                    "draft.png"
                } else {
                    "target.png"
                };
                write_png(&dir.join(name), &frame)?;
                if *stage == Shot::Draft {
                    *stage = Shot::Target;
                    self.drawn = 0;
                } else {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
        Ok(())
    }
}

struct ShotTag;

fn received(ctx: &egui::Context) -> Vec<Frame> {
    ctx.input(|input| {
        input
            .raw
            .events
            .iter()
            .filter_map(|event| match event {
                egui::Event::Screenshot {
                    image, user_data, ..
                } if user_data
                    .data
                    .as_ref()
                    .is_some_and(|d| d.downcast_ref::<ShotTag>().is_some()) =>
                {
                    Frame::new(
                        image.size[0] as u32,
                        image.size[1] as u32,
                        image.as_raw().to_vec(),
                    )
                    .ok()
                }
                _ => None,
            })
            .collect()
    })
}

pub fn frame_path(dir: &Path, seq: u64) -> PathBuf {
    dir.join(format!("frame-{seq:05}.png"))
}

/// Highest frame number already in `dir`, or 0.
pub fn latest_seq(dir: &Path) -> Result<u64, String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    Ok(entries
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter_map(|name| {
            name.strip_prefix("frame-")?
                .strip_suffix(".png")?
                .parse()
                .ok()
        })
        .max()
        .unwrap_or(0))
}
