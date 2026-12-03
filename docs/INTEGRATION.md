# Adding live settings to a Rust application

The core is independent of GUI types. Integrate it once, expose explicit presentation properties and let the host keep ownership of widgets, documents and actions. The egui and Iced examples are complete reference integrations.

## Minimal host path

1. Add `rust-ui-live-core` as a local path or pinned Git dependency. No crate publication is required.
2. Build a `Schema` containing property IDs, descriptions and kinds: Number, Colour, Boolean, Text or Choice.
3. Supply a valid bundled `Document` as an explicit startup baseline.
4. Construct `LiveFile`, then `EditSession`, then `Runtime::start(session, watch, optional_manifest, wake)`.
5. In the UI loop, read `runtime.snapshot()` and map values onto actual framework styles/layout. Keep app state separate.
6. Notify the framework to redraw through `wake`. egui uses `Context::request_repaint`; the Iced example uses its normal subscription loop.
7. Optionally report layout/view metadata through `runtime.record_observation`, including the snapshot revision used by that pass.
8. Consume `runtime.close_requested()` if exposing the close command, and drop the runtime on normal shutdown.

The examples' nine-property schema and fixtures live in `rust-ui-live-sample`; real applications should define their own registry. A full theme model can be supplied through a host adapter rather than duplicated in the core.

## Capability rules

Only values actually consumed by the host are editable. Unknown properties reject the candidate. Use logical units and document framework-specific conversions. IDs must remain stable across redraws. The common document does not guarantee identical pixels across frameworks.

Text input, selection, focus and document state stay owned by the host. A live colour or spacing edit should not reconstruct them. Fixture switching is an explicit sample-state operation; it can legitimately change scroll extents and is separate from state preservation during ordinary styling edits.

## Development versus normal builds

Gate the watcher and editing endpoint behind the host's development feature or launch option. A normal application must still load or embed the saved presentation values without a control process. The provided previews are explicitly development apps, so watching is their default.

## Rust source saves

`scripts/watch-source.ps1` is the Windows reference runner for these examples. It watches source/manifests, compiles targeted packages, copies executables into a separate run directory and swaps processes only after a successful build. It preserves the examples' sample input using their status/restore options. It waits while a presentation preview is dirty.

It does not hot-patch Rust instructions. General applications need their own state-restoration policy and lifecycle integration. Do not point the example runner at installed products or claim that restarting an arbitrary host preserves its documents.

## Observation

No screen automation is required for edits, direct status or lifecycle checks. Prefer an existing framework inspection/capture facility if richer rendering evidence is needed. Current built-in reports distinguish accepted state from egui layout or Iced view construction. Pixel-level verification remains separate.
