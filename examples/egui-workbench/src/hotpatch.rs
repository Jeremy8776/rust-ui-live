//! Optional Rust code hot-patching through Dioxus subsecond (feature `hotpatch`).
//!
//! shortcut: copied from the egui sample's `hotpatch.rs`, because both are binary crates and
//! cannot share a module; move both into a small shared crate if a third host needs it.
//!
//! Run under `dx serve --hot-patch`: dx recompiles changed functions of this binary crate and
//! sends a patch; subsecond swaps the function bodies in this process. [`call2`] marks the UI
//! entry point so the next frame runs the newest code while app state stays in memory.
//! Without the feature, or without dx, everything here is a plain function call.
//!
//! Limits found with dx 0.7.11 on Windows (decision 0002): only this tip crate is patched;
//! struct layout changes need a restart; patched functions with stack frames over 4 KiB crash,
//! hence `opt-level = 1` for this package; statics of this crate are not shared with patched
//! code, so the patch counter lives in the core runtime.
use std::sync::{Arc, atomic::AtomicU64};

#[cfg(feature = "hotpatch")]
pub fn connect(ctx: eframe::egui::Context, patches: Arc<AtomicU64>) {
    dioxus_devtools::connect_subsecond();
    subsecond::register_handler(Arc::new(move || {
        patches.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        ctx.request_repaint();
    }));
}

#[cfg(not(feature = "hotpatch"))]
pub fn connect(_ctx: eframe::egui::Context, _patches: Arc<AtomicU64>) {}

/// Call `f(a, b)` through the hot-patch jump table, so a patched `f` runs on the next call.
///
/// Takes a function pointer, never a capturing closure: subsecond 0.7 treats any callable the
/// size of a pointer as a function pointer, so a closure capturing one reference is looked up by
/// that reference and silently never patched. A function pointer is keyed by the function's own
/// address, which the patch's jump table maps to the new body.
#[cfg(feature = "hotpatch")]
pub fn call2<A, B, R>(f: fn(A, B) -> R, a: A, b: B) -> R {
    subsecond::HotFn::current(f).call((a, b))
}

#[cfg(not(feature = "hotpatch"))]
pub fn call2<A, B, R>(f: fn(A, B) -> R, a: A, b: B) -> R {
    f(a, b)
}

/// Call a function pointer read from data (such as the design registry) through the jump
/// table. A plain call through a stored pointer keeps running the original body after a patch.
#[cfg(feature = "hotpatch")]
pub fn call1<A, R>(f: fn(A) -> R, a: A) -> R {
    subsecond::HotFn::current(f).call((a,))
}

#[cfg(not(feature = "hotpatch"))]
pub fn call1<A, R>(f: fn(A) -> R, a: A) -> R {
    f(a)
}
