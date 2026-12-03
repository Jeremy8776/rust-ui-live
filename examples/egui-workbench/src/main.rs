//! Design workbench for the egui sample.
//!
//! A tiny binary crate that draws one design from `designs/` with sample data, in a fixed-size
//! window. Under `dx serve --hot-patch --features hotpatch` each saved edit to a design is
//! patched into the running window in about a second, and the frame is captured to
//! `--frames DIR` with a pixel diff against the one before.
//!
//! `--snapshot DIR` is the check that `rust-ui-live promote` runs: draw the draft, then the real
//! target function from the library, write `draft.png` and `target.png`, and exit.
//!
//! Invariant: the window size, theme and sample data are fixed, so frames from live runs and
//! snapshot runs of the same code are pixel-identical on one machine.
mod designs;
mod hotpatch;
mod shots;

use eframe::egui;
use shots::{Shot, Shots};
use std::{
    path::PathBuf,
    sync::{Arc, atomic::AtomicU64},
};

const SIZE: [f32; 2] = [520.0, 360.0];
const HELP: &str = "rust-ui-live-egui-workbench [--design NAME] [--frames DIR] [--snapshot DIR] [--list]\n\n--design NAME   Design to show (default: the first)\n--frames DIR    Where live frames go (default: .local/workbench/NAME/frames)\n--snapshot DIR  Write draft.png and target.png to DIR, then exit\n--list          List designs";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let Some(options) = Options::parse(std::env::args().skip(1))? else {
        return Ok(());
    };
    let design = designs::find(&options.design)
        .ok_or_else(|| format!("Unknown design '{}'; use --list", options.design))?;
    let snapshot = options.snapshot.clone();
    let native = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(format!("Workbench: {}", design.name))
            .with_inner_size(SIZE)
            .with_resizable(false),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    let shots = match &options.snapshot {
        Some(dir) => Shots::snapshot(dir.clone()),
        None => Shots::live(options.frames.clone())?,
    };
    eframe::run_native(
        "rust-ui-live-workbench",
        native,
        Box::new(move |context| {
            let patches = Arc::new(AtomicU64::new(0));
            hotpatch::connect(context.egui_ctx.clone(), Arc::clone(&patches));
            Ok(Box::new(Workbench {
                design,
                patches,
                shots,
            }))
        }),
    )?;
    if let Some(dir) = snapshot {
        for name in ["draft.png", "target.png"] {
            if !dir.join(name).exists() {
                return Err(format!("Snapshot did not write {name}").into());
            }
        }
    }
    Ok(())
}

struct Options {
    design: String,
    frames: PathBuf,
    snapshot: Option<PathBuf>,
}

impl Options {
    fn parse(mut args: impl Iterator<Item = String>) -> Result<Option<Self>, String> {
        let (mut design, mut frames, mut snapshot) = (designs::ALL[0].name.to_owned(), None, None);
        while let Some(flag) = args.next() {
            let mut value = || args.next().ok_or_else(|| format!("{flag} needs a value"));
            match flag.as_str() {
                "--help" | "-h" => {
                    println!("{HELP}");
                    return Ok(None);
                }
                "--list" => {
                    designs::ALL.iter().for_each(|d| println!("{}", d.name));
                    return Ok(None);
                }
                "--design" => design = value()?,
                "--frames" => frames = Some(PathBuf::from(value()?)),
                "--snapshot" => snapshot = Some(PathBuf::from(value()?)),
                _ => return Err(format!("Unknown option '{flag}'; use --help")),
            }
        }
        let frames =
            frames.unwrap_or_else(|| PathBuf::from(format!(".local/workbench/{design}/frames")));
        Ok(Some(Self {
            design,
            frames,
            snapshot,
        }))
    }
}

struct Workbench {
    design: &'static designs::Design,
    patches: Arc<AtomicU64>,
    shots: Shots,
}

impl eframe::App for Workbench {
    fn ui(&mut self, root: &mut egui::Ui, _frame: &mut eframe::Frame) {
        hotpatch::call2(Workbench::show, self, root);
    }
}

impl Workbench {
    fn show(&mut self, root: &mut egui::Ui) {
        let ctx = root.ctx().clone();
        let mut style = (*ctx.global_style()).clone();
        style.visuals = egui::Visuals::light();
        root.set_style(style);
        let draw = match self.shots.stage() {
            Shot::Target => self.design.target,
            Shot::Draft => self.design.draft,
        };
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(egui::Color32::WHITE)
                    .inner_margin(16.0),
            )
            .show(root, |ui| hotpatch::call1(draw, ui));
        let patch = self.patches.load(std::sync::atomic::Ordering::Relaxed);
        if let Err(error) = self.shots.after_draw(&ctx, patch) {
            eprintln!("workbench: {error}");
        }
    }
}
