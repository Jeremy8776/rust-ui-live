//! Captured application frames and pixel diffs, free of toolkit types.
//!
//! A host converts its own screenshot into [`Frame`] (straight RGBA, row-major,
//! `width * height * 4` bytes). The runtime stores numbered PNGs beside the
//! session manifest; clients decode two of them and call [`diff`]. Frames are
//! development evidence for a running app, not a physical display measurement.
use serde::{Deserialize, Serialize};
use std::{fs, io::BufWriter, path::Path, path::PathBuf};

/// Largest accepted frame edge, to bound memory for decoded files.
pub const MAX_EDGE: u32 = 8192;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Frame {
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Result<Self, String> {
        if width == 0 || height == 0 || width > MAX_EDGE || height > MAX_EDGE {
            return Err(format!(
                "Frame size {width}x{height} is outside 1..={MAX_EDGE}"
            ));
        }
        if rgba.len() != width as usize * height as usize * 4 {
            return Err("Frame buffer length does not match its size".into());
        }
        Ok(Self {
            width,
            height,
            rgba,
        })
    }
}

/// What the host knew when it drew the captured frame.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct FrameMeta {
    /// `state.revision` used to draw the frame.
    pub ui_revision: u64,
    /// Code patches applied in this process before the frame (0 without hot-patching).
    pub patch: u64,
    /// Why it was captured: `startup`, `request`, `revision` or `patch`.
    pub reason: String,
}

/// A stored frame as reported to clients.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct FrameInfo {
    pub seq: u64,
    pub path: PathBuf,
    pub previous: Option<PathBuf>,
    pub width: u32,
    pub height: u32,
    pub pid: u32,
    pub captured_unix_ms: u128,
    #[serde(flatten)]
    pub meta: FrameMeta,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct FrameDiff {
    pub size_changed: bool,
    pub changed_pixels: u64,
    pub total_pixels: u64,
    pub changed_ratio: f64,
    /// `[x, y, width, height]` of all changed pixels, if any.
    pub bounds: Option<[u32; 4]>,
}

pub fn unix_ms() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis())
}

pub fn write_png(path: &Path, frame: &Frame) -> Result<(), String> {
    let file = fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut encoder = png::Encoder::new(BufWriter::new(file), frame.width, frame.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer
        .write_image_data(&frame.rgba)
        .map_err(|e| e.to_string())?;
    writer.finish().map_err(|e| e.to_string())
}

pub fn read_png(path: &Path) -> Result<Frame, String> {
    let file = fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut decoder = png::Decoder::new(std::io::BufReader::new(file));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
    let (width, height) = (reader.info().width, reader.info().height);
    if width > MAX_EDGE || height > MAX_EDGE {
        return Err("Stored frame is too large".into());
    }
    let mut buffer = vec![0; reader.output_buffer_size().ok_or("Frame too large")?];
    let info = reader.next_frame(&mut buffer).map_err(|e| e.to_string())?;
    if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
        return Err("Only 8-bit RGBA frames are supported".into());
    }
    buffer.truncate(info.buffer_size());
    Frame::new(width, height, buffer)
}

/// Exact pixel comparison. Different sizes count every pixel of `after` as changed.
pub fn diff(before: &Frame, after: &Frame) -> FrameDiff {
    let total = u64::from(after.width) * u64::from(after.height);
    if before.width != after.width || before.height != after.height {
        return FrameDiff {
            size_changed: true,
            changed_pixels: total,
            total_pixels: total,
            changed_ratio: 1.0,
            bounds: Some([0, 0, after.width, after.height]),
        };
    }
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (u32::MAX, u32::MAX, 0, 0);
    let mut changed = 0u64;
    for (index, (a, b)) in before
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(after.rgba.as_chunks::<4>().0)
        .enumerate()
    {
        if a != b {
            changed += 1;
            let (x, y) = (index as u32 % after.width, index as u32 / after.width);
            (min_x, min_y) = (min_x.min(x), min_y.min(y));
            (max_x, max_y) = (max_x.max(x), max_y.max(y));
        }
    }
    FrameDiff {
        size_changed: false,
        changed_pixels: changed,
        total_pixels: total,
        changed_ratio: if total == 0 {
            0.0
        } else {
            changed as f64 / total as f64
        },
        bounds: (changed > 0).then(|| [min_x, min_y, max_x - min_x + 1, max_y - min_y + 1]),
    }
}

/// `after` dimmed to grey with changed pixels in magenta. Same-size frames only.
pub fn diff_image(before: &Frame, after: &Frame) -> Option<Frame> {
    if before.width != after.width || before.height != after.height {
        return None;
    }
    let rgba = before
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(after.rgba.as_chunks::<4>().0)
        .flat_map(|(a, b)| {
            if a == b {
                let grey = ((u16::from(b[0]) + u16::from(b[1]) + u16::from(b[2])) / 3) as u8;
                let dim = 160 + grey / 3;
                [dim, dim, dim, 255]
            } else {
                [255, 0, 200, 255]
            }
        })
        .collect();
    Some(Frame {
        width: after.width,
        height: after.height,
        rgba,
    })
}
