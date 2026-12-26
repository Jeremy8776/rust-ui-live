# Decision 0002: Rust code hot-patching and frame verification

3 December 2026. Prototype on branch `feat/hotpatch-verify`. Status: proposed, measured on the egui sample only.

## Goal

Edit Rust UI code in a running app and see the change in about a second, without a restart and without losing app state. The SwiftUI preview and React Fast Refresh experience, for Rust. Every applied change should also be checked against a real captured frame.

## What was built

- **Hot-patch backend.** The egui sample has an optional `hotpatch` feature. Run under `dx serve --hot-patch` (Dioxus CLI 0.7.11), and dx recompiles only the changed functions of the binary crate. It then sends a patch, and Dioxus `subsecond` swaps those function bodies inside the running process. The app calls its UI entry point through `subsecond::HotFn` with a function pointer, so the next frame runs the new code. Window, typed text, counter and scroll position stay in memory. Without the feature the hook is a plain function call. The existing Cargo rebuild/restart runner is unchanged and still the fallback.
- **Frame capture in the protocol.** The runtime has a new `capture` operation and a `frame` field on every response. The host captures the frame it just painted at startup, after each accepted presentation revision, after each applied code patch, and on request. The worker stores numbered PNGs in `<session>.frames/`, keeps the newest 32 and continues numbering across restarts. The core is toolkit-free: hosts hand over plain RGBA.
- **CLI `frame`.** `rust-ui-live frame --session PATH [--capture] [--after SEQ]` waits for the next frame, then prints its metadata (revision, patch count, reason, process, capture time). It also prints an exact pixel diff against the previous frame, with changed-pixel count and bounding box, and writes a magenta-on-grey diff image.
- **Measurement.** `crates/cli/examples/edit_to_frame.rs` edits a `Code marker N` literal in the UI source. It then waits for the first frame from new code (higher patch count, or a new process) and reports save-to-captured-frame time and changed pixels.

## Measurements

Windows 11, Rust 1.98.1, egui sample, one Cargo process with eight jobs. Time runs from the source write to the moment the app read back the pixels of the first frame drawn by new code. Each run changed one label, and the pixel diff confirmed it (51 to 67 changed pixels).

| Path | Runs | Median | Range | Process |
| --- | --- | --- | --- | --- |
| subsecond hot-patch (`dx serve --hot-patch`) | 5 | 1.33 s | 1.22 to 1.49 s | same PID for all runs |
| Cargo rebuild/restart (`rust-ui-live dev`) | 5 | 3.69 s | 3.33 to 4.39 s | new PID every run |

- dx reported 1.19 to 1.46 s per patch. The rest of the time is file-change detection, the patch handler and the next painted frame.
- The first `dx serve` build took 42 s from cold, and 2.5 to 5 s after that. Installing `dx` once took 4 minutes.
- A request-only capture (`frame --capture`) returned in about 0.3 s.
- The rebuild figure is for this small sample. PhotoCraft's measured incremental rebuild is 84 s. A hot-patch compiles only the changed binary crate's code, so it should stay near the low seconds, but it has **not** been measured on PhotoCraft.
- With hot-patching, an unsaved presentation preview (a 320 px sidebar and a new heading) stayed applied across a code patch: same process, still dirty, visible in the captured frame. The restart runner must wait for such previews to be saved or reverted first.

## Limits found

Each was reproduced, not taken from documentation.

1. **Large stack frames crash on Windows.** A patched function with a frame over 4 KiB, which makes it call `__chkstk`, overflows the main stack as soon as it runs. This happens whatever its body does. A minimal eframe app with one 16 KiB local reproduces it; without the local it patches cleanly. A larger 8 MiB main stack did not help. Debug-build egui UI functions exceed 4 KiB, so the sample sets `opt-level = 1` for its own package only. Debug assertions, which subsecond needs, stay on. This is a mitigation, not a fix: any patched function that still exceeds 4 KiB will crash. It should be reported upstream with the probe. (Update, 26 December 2026: reported and explained upstream by others. A one-line dx fix, not yet released, removes the crash in a locally built dx; see [the record](../validation/2026-12-26-windows-stack-frames.md).)
2. **Closures capturing one reference are never patched.** subsecond 0.7 treats any pointer-sized callable as a function pointer, so `subsecond::call(|| draw(ui))` is looked up by the captured reference and silently runs old code. The sample passes a function pointer (`call2(Preview::show, self, root)`), which is keyed by the function's own address.
3. **Statics in the patched crate are not shared.** A patch counter held in the binary crate stayed 0 in patched code while the original handler incremented it. The counter now lives in the core runtime, a crate that is never patched.
4. **Only the binary crate is patched.** (Superseded 6 December 2026: library crates patch when the boundary has a public symbol; see [the record](../validation/2026-12-06-library-boundaries.md).) An edit to `rust-ui-live-sample` failed in dx (`Missing rustc args for replay`). The app kept running the old code, and that dx session then failed every later build until it was restarted. Hosts that keep UI code in a library crate need workspace support or a restructure first. PhotoCraft's layout has not been checked against this.
5. **Struct layout changes corrupt the app.** Adding a field to `Preview` and patching made the patched code read the old object with the new layout. Rust's debug checks then aborted the process (`unreachable_unchecked` reached). dx does not detect this. A layout change must trigger a restart.

## Decision

- Keep Cargo rebuild/restart as the default, safe path. It handles every change and restores sample state.
- Offer hot-patching as an opt-in `hotpatch` feature for function-body edits in the binary crate. Document limits 1 to 5. Do not claim it for library crates, struct changes or other platforms until each is measured.
- Keep frame capture and `rust-ui-live frame` on every path. It is the verification step for both backends, and it already gives an agent or a person a real picture and pixel diff after each change.
- Next: a runner mode that drives `dx serve` and falls back to rebuild/restart when a patch fails or the process exits; report limit 1 upstream; measure on a crate laid out like PhotoCraft's before any adoption claim. The Iced sample does not have frame capture or hot-patching yet.

## Reproduce

```powershell
cargo install dioxus-cli@0.7.11 --locked -j 8 --features disable-telemetry,no-downloads --root .local/tools
$env:CARGO_BUILD_JOBS = 8
.local/tools/bin/dx.exe serve --hot-patch -p rust-ui-live-demo --features hotpatch --windows --interactive=false "--args=--config C:/full/path/live.json --session C:/full/path/session.json"
```

Then, from another terminal:

```powershell
cargo build -p rust-ui-live --examples --locked -j 8
.\target\debug\examples\edit_to_frame.exe --session C:/full/path/session.json --source examples/egui-preview/src/main.rs --runs 5
.\target\debug\rust-ui-live.exe frame --session C:/full/path/session.json --capture
```

For the rebuild baseline, run `rust-ui-live dev --sample egui` and point the same harness at `.local/dev-rust-ui-live-demo/session.json`.
