# First-slice validation

3 December 2026. Development build on Windows x64, rustc 1.98.1, egui/eframe 0.36.2, OpenGL backend. No release or existing-app integration is claimed.

## Completed

- `cargo test -p rust-ui-live-core --locked -j 8`: six tests passed. Coverage includes complete-candidate rejection, missing files, deletion/recovery, formatting-only changes, incomplete/replacement saves, oversized files and invalid baselines.
- `cargo test -p rust-ui-live-demo --locked --offline -j 8`: one CPU-only egui layout test passed. Text, counter, selection, checkbox and scroll state survive valid edits; invalid saves preserve accepted settings and recover after correction. Texture deltas are intentionally discarded; this test does not render through a GPU.
- `cargo build -p rust-ui-live-demo --locked --offline -j 8`: compiled the native example.
- Targeted Clippy with `--all-targets --locked --offline -j 8 -- -D warnings` passed for each of the two packages, sequentially.
- `--describe` returned all six property IDs with types and numeric bounds without opening a window.

## Native direct-status check

Ran the compiled executable with an ignored development settings copy and `--status-file`. No screen input or computer-use verification was used for this check.

Saved sidebar widths of 200 and 220 logical points, with row spacing 22. The app reported the matching accepted values and actual sidebar layout width, advanced revisions and kept the same process. An incomplete JSON save preserved the previous values/revision and reported an error. Restoring the baseline cleared the error and advanced the revision in the same process.

The two save-to-status observations were 47 ms and 94 ms. These are a small app-reported layout/telemetry check, not a 30-edit benchmark, screenshot test or measurement of physical display latency. Do not advertise them as frame-performance guarantees.

## Limits and next work

- Pixel-level appearance and focus behaviour have not been independently verified.
- No computer-use dependency is required. Direct status is explicitly labelled as an egui layout pass, not a screenshot.
- Iced, ArtCraft adoption, `.rs` hot-patching, structured preview/save/undo and the 30-edit frame benchmark remain open.
- Ordinary file saves persist directly to development configuration; they are not temporary runtime previews.
- Offline initial resolution could not select cached yanked transitive versions. A Cargo index refresh and a few small crate downloads resolved the lockfile; subsequent checks used `--locked --offline`.

No workspace-wide build, local CI, model call, model download, package publication or installation change was performed.
