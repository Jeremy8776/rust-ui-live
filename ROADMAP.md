# Roadmap

Updated 3 December 2026. The initial plan now has a working development implementation. The current supported target is Windows x64; this is not a suite-wide adoption or a signed release.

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

- [#1](https://github.com/Jeremy8776/rust-ui-live/issues/1): reuse and bounded scope. The selected code-update backend is Cargo rebuild/restart. Subsecond and native-theme remain optional future evaluations, not dependencies silently rebuilt here.
- [#2](https://github.com/Jeremy8776/rust-ui-live/issues/2): shared loader and editing core.
- [#3](https://github.com/Jeremy8776/rust-ui-live/issues/3): native egui proof.
- [#4](https://github.com/Jeremy8776/rust-ui-live/issues/4): Iced proof and shared contract.
- [#5](https://github.com/Jeremy8776/rust-ui-live/issues/5): editing controls and persistence.
- [#6](https://github.com/Jeremy8776/rust-ui-live/issues/6): existing-app pilot, still open.

## Next qualification work

- [x] Trial the real launcher UI separately on P0-1 and P0-2, with an in-memory backend.
- [ ] Trial the merged launcher combination after its source conflicts are resolved.
- [ ] Physical-frame/screenshot evidence and independent focus qualification.
- [ ] macOS, Linux and browser/Wasm validation.
- [x] Evaluate subsecond hot-patching on the egui sample: prototype and measurements in [decision 0002](docs/decisions/0002-code-hotpatch-and-frame-verification.md).
- [x] App-captured frames with pixel diffs after each change (egui).
- [ ] Runner mode driving `dx serve` with rebuild fallback; Windows `__chkstk` crash reported upstream; Iced capture.
- [ ] Broader theme import/export, additional adapters and an optional visual editor.
- [ ] Signed packaging and package publication, separately approved.

The library deliberately does not provide a new compiler, renderer, universal widget language, arbitrary source rewriting or remote collaboration service.
