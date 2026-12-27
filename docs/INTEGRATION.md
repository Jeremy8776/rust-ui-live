# Adding live settings to a Rust application

The core is independent of GUI types. Integrate it once, expose explicit presentation properties and let the host keep ownership of widgets, documents and actions. The egui and Iced examples are complete reference integrations.

## Minimal host path

1. Add `rust-ui-live-core` as a local path or pinned Git dependency. No crate publication is required.
2. Build a `Schema` containing property IDs, descriptions and kinds: Number, Colour, Boolean, Text or Choice.
3. Supply a valid bundled `Document` as an explicit startup baseline.
4. Construct `LiveFile`, then `EditSession`, then `Runtime::start(session, watch, optional_manifest, wake)`. `LiveFile::new` returns an error for a faulty schema: duplicate IDs, inverted or non-finite number ranges, or a Choice without options.
5. In the UI loop, read `runtime.snapshot()` and map values onto actual framework styles/layout. Keep app state separate.
6. Notify the framework to redraw through `wake`. egui uses `Context::request_repaint`; the Iced example uses its normal subscription loop. It is called only when the state changed, or for a capture or close request, so do not rely on a polling client to redraw the app.
7. Optionally report layout/view metadata through `runtime.record_observation`, including the snapshot revision used by that pass.
8. For code hot-patching, also capture frames: after drawing, on the first frame, after each patch and when `runtime.take_capture_request()` is true, pass the pixels to `runtime.record_frame`. The egui sample's [capture.rs](../examples/egui-preview/src/capture.rs) does this. The runner accepts a patch only when it sees a newer frame.
9. Consume `runtime.close_requested()` if exposing the close command, and drop the runtime on normal shutdown. That removes the session manifest. The runner needs this, with a success exit status, to tell a closed window from a crash.

The examples' nine-property schema and fixtures live in `rust-ui-live-sample`; real applications should define their own registry. A full theme model can be supplied through a host adapter rather than duplicated in the core.

## Capability rules

Only values actually consumed by the host are editable. Unknown properties reject the candidate. Use logical units and document framework-specific conversions. IDs must remain stable across redraws. The common document does not guarantee identical pixels across frameworks.

Text input, selection, focus and document state stay owned by the host. A live colour or spacing edit should not reconstruct them. Fixture switching is an explicit sample-state operation; it can legitimately change scroll extents and is separate from state preservation during ordinary styling edits.

## Development versus normal builds

Gate the watcher and editing endpoint behind the host's development feature or launch option. A normal application must still load or embed the saved presentation values without a control process. The provided previews are explicitly development apps, so watching is their default.

## Rust source saves

`rust-ui-live dev` is the native Rust runner. It watches source/manifests, compiles one targeted package with `--locked -j 8`, copies executables into a separate run directory and swaps processes only after a successful build. It waits while a presentation preview is dirty. No Python or PowerShell helper is required. The superseded PowerShell source watcher has been removed; use the Rust command for source saves.

For a host that accepts the same options as the examples:

```sh
rust-ui-live dev --manifest-path /path/to/Cargo.toml --package my-preview --watch /path/to/shared-ui -- --config /path/to/live.json --session "{session}" --status-file "{state}" --restore-state "{state}"
```

Repeat `--watch` when multiple source roots matter. Directory watches include Rust, TOML, TSV and shader files; explicitly watch other assets, for example `--watch /path/to/defaults.json`. Generated `target`, `.git`, `.local`, `.worktrees`, `.claude` and `node_modules` directories are skipped. Ordinary live JSON files do not trigger a compile.

Arguments after `--` are passed directly to the host, with native absolute paths substituted for `{session}`, `{state}` and `{run}`. No shell interprets them. Only `{session}` is required. State-file format and restoration belong to the host; these option names are examples, not universal GUI APIs. Use a separate run directory for each development process. A lock or session manifest left by a process that no longer runs is replaced at startup, together with an old stop file and the earlier run's copied preview executables. A live runner or app is never taken over.

Closing the window normally ends the run. The app must exit with success and have removed its session manifest. Any other exit is treated as a crash: the runner rebuilds and reopens the app once.

The default backend does not hot-patch Rust instructions. On Windows, `--experimental-hotpatch` with `--patch-root` tries eligible code patches first, for the samples and for your own egui app ([guide](LIBRARY-HOTPATCH.md)). `--patch-root` and `--patch-features` are refused without `--experimental-hotpatch`, unless `--restart-only` is given. Everything else falls through to rebuild/restart. See [decision 0004](decisions/0004-ordered-live-update-fallbacks.md). General applications need their own state-restoration policy and lifecycle integration. Do not point the example runner at installed products or claim that restarting an arbitrary host preserves its documents.

The [ArtCraft Launcher trial](../integrations/craft-launcher/README.md) hosts an existing UI crate without changing its source or installation behaviour.

## Observation

No screen automation is required for edits, direct status or lifecycle checks. Prefer an existing framework inspection/capture facility if richer rendering evidence is needed. Current built-in reports distinguish accepted state from egui layout or Iced view construction. Pixel-level verification remains separate.
