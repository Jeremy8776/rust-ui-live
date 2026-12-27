# Roadmap

Updated 27 December 2026. The initial plan now has a working development implementation. The current supported target is Windows x64; this is not a suite-wide adoption or a signed release.

## Working first version

- [x] Toolkit-independent typed property registry and bounded file reloads.
- [x] Whole-batch validation, diagnostics and last-valid recovery.
- [x] Real native egui and Iced examples sharing the same document and editing core.
- [x] Text, colours, numbers, visibility and isolated sample fixtures.
- [x] Direct discovery, inspection, temporary preview, undo, revert, save and close.
- [x] Expected-revision checks, external-edit conflicts, checked atomic replacement and read-only-file failure handling.
- [x] Ordinary editor saves without a connected tool.
- [x] Native direct-API smoke checks and fresh-process restoration.
- [x] Thirty-save app-observation measurements in each framework, with the measurement boundary disclosed.
- [x] Native Rust source-save build/restart runner; invalid source keeps the previous app. Per-platform validation is recorded separately.
- [x] Sample input restoration after source rebuilds, with pending previews protected.
- [x] Portable Windows development packaging script.

See [validation](docs/validation/2026-12-03-v01.md), [integration](docs/INTEGRATION.md) and [protocol](docs/PROTOCOL.md).

## Tracking

All six initial issues are closed. Work that is still open is noted here or listed under the next heading.

- [#1](https://github.com/Jeremy8776/rust-ui-live/issues/1): reuse and bounded scope. The selected code-update backend is Cargo rebuild/restart. Subsecond is now an opt-in egui experiment; native-theme evaluation remains open.
- [#2](https://github.com/Jeremy8776/rust-ui-live/issues/2): shared loader and editing core.
- [#3](https://github.com/Jeremy8776/rust-ui-live/issues/3): native egui proof.
- [#4](https://github.com/Jeremy8776/rust-ui-live/issues/4): Iced proof and shared contract.
- [#5](https://github.com/Jeremy8776/rust-ui-live/issues/5): editing controls and persistence.
- [#6](https://github.com/Jeremy8776/rust-ui-live/issues/6): existing-app pilot, closed 5 December 2026. The remaining launcher work is listed below.

## Next qualification work

- [x] Trial the real launcher UI separately on P0-1 and P0-2, with an in-memory backend.
- [ ] Trial the merged launcher combination after its source conflicts are resolved.
- [ ] Physical-frame/screenshot evidence and independent focus qualification.
- [ ] macOS, Linux and browser/Wasm validation of native windows. CI already runs the core and CLI tests and the runner lifecycle check on macOS and Linux.
- [x] Evaluate subsecond hot-patching on the egui sample: prototype and measurements in [decision 0002](docs/decisions/0002-code-hotpatch-and-frame-verification.md).
- [x] App-captured frames with pixel diffs after each change (egui).
- [x] Managed opt-in Windows egui `dx serve` adapter with compiler snapshot, captured-frame acknowledgement and rebuild fallback.
- [x] Find and test a fix for the Windows `__chkstk` backend failure, in a locally built dx ([record](docs/validation/2026-12-26-windows-stack-frames.md)).
- [ ] Move to a released dx that contains that fix, then review the `opt-level = 1` workaround.
- [ ] Add Iced capture.
- [x] Ordered native runner with explicit patch/rebuild choices, decision logs, initial-build recovery, bounded startup recovery and last-verified executable fallback.
- [x] Conservative syntax gate routes declared type/signature changes around patching in the managed sample.
- [ ] Broader ABI/state compatibility qualification; the syntax gate is not a memory-safety proof.
- [x] Hot-patch UI code in a library crate on the Windows egui library sample: exported boundaries, a startup check for unpatchable ones, and pixel-diff proof. See the [guide](docs/LIBRARY-HOTPATCH.md) and [record](docs/validation/2026-12-06-library-boundaries.md).
- [x] Hot-patch any configured Windows egui app from the managed runner (`--patch-root`), run on a private copy of the launcher with its mock backend ([record](docs/validation/2026-12-26-configured-apps.md)).
- [ ] Move a real application's UI library (the launcher) to `rust-ui-live-hot` and qualify dependency changes, other platforms and large PDBs.
- [ ] Shorten the restart of a large app after an edit that cannot be patched: it now builds twice, once with Cargo and once with dx.
- [ ] Add a real Iced source hot-reload path and qualify state preservation; connect native framework tooling where appropriate.
- [ ] Additional adapters with per-platform capability tests; broad Rust GUI coverage is the goal, not a current claim.
- [ ] Signed packaging and package publication, separately approved.

The product is a live development loop over real application source. The design workbench and promote command have been withdrawn; no separate visual editor or draft-to-production workflow is planned. The library does not provide a new compiler, renderer, universal widget language, arbitrary source rewriting or remote collaboration service.
