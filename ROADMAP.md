# Roadmap

Updated 3 December 2026. The first core and native sample are in development under [decision 0001](docs/decisions/0001-small-file-driven-proof.md). Wider practical comparisons and milestone completion remain open. No release has been published.

The primary outcome is an live editing loop: request a UI change and watch it appear in the running application. Framework count and a manual visual editor are secondary to that loop, reliable saving and truthful capability reporting. See the [live workflow](docs/LIVE-WORKFLOW.md).

## GitHub work queue

| Milestone | Tracked work |
| --- | --- |
| [M0](https://github.com/Jeremy8776/rust-ui-live/milestone/1) | [#1: Reuse and scope decision](https://github.com/Jeremy8776/rust-ui-live/issues/1) |
| [M1](https://github.com/Jeremy8776/rust-ui-live/milestone/2) | [#2: Shared loader](https://github.com/Jeremy8776/rust-ui-live/issues/2), [#3: egui proof](https://github.com/Jeremy8776/rust-ui-live/issues/3) |
| [M2](https://github.com/Jeremy8776/rust-ui-live/milestone/3) | [#4: Iced and adapter contract](https://github.com/Jeremy8776/rust-ui-live/issues/4) |
| [M3](https://github.com/Jeremy8776/rust-ui-live/milestone/4) | [#5: Editing controls and persistence](https://github.com/Jeremy8776/rust-ui-live/issues/5) |
| [M4](https://github.com/Jeremy8776/rust-ui-live/milestone/5) | [#6: Existing-app pilot](https://github.com/Jeremy8776/rust-ui-live/issues/6) |

Issues carry the working acceptance checklist. Update this roadmap when scope or milestone gates change.

## M0: Establish what to reuse

**Depends on:** nothing. **Status:** bounded source-based decision accepted for the first slice; practical comparisons remain outstanding.

- [ ] Evaluate native-theme as the shared theme model or an import/export boundary.
- [ ] Evaluate egui's existing inspection protocol and egui-thematic before writing equivalents.
- [ ] Assess the complete development tool loop: property discovery, update, rendered verification, undo and persistence. Record which parts existing tools cover.
- [ ] Assess Subsecond and Iced's existing hot-reload path with a real manual `.rs` UI edit, including separate workspace libraries and the rebuild fallback. Manual and development tool source edits use the same compile/update backend.
- [ ] Record exact versions, licences, platform prerequisites and workspace restrictions.
- [ ] Decide whether to integrate, contribute upstream, build only the missing workflow, or stop.
- [x] Select MIT for original code and record the bounded first-slice decision.

**Exit gate:** a short decision record with a feature-gap table, evidence and a bounded first slice. Documentation claims are not successful local runs. If an existing project meets the whole need, prefer an integration guide or contribution over a duplicate tool.

## M1: Live egui proof

**Depends on:** M0.

- [ ] Implement only the shared data, validation and reload behaviour needed for a small example.
- [ ] Expose a few appearance and layout properties in a native egui settings screen.
- [ ] Have an existing development tool make an initial change, a relative refinement and an undo through the file-based workflow, and verify the visible result.
- [ ] Verify manual-only presentation-file edits without a development tool connection, then alternate manual and development tool edits through the same reload path.
- [ ] Keep the last valid configuration after invalid or incomplete saves.
- [ ] Preserve application state, focus where feasible, and stable widget identities.
- [ ] Record prompt-to-result and edit-to-visible timing separately; verify no Rust compilation or app restart occurs for supported data edits.

**Exit gate:** a repeatable Windows demo, commands, exact dependency versions and a results record. Desired warm edit latency is p95 below 250 ms over 30 edits on a named machine; this is a target, not a measured claim. Show any missed target honestly.

## M2: Prove the shared core with Iced

**Depends on:** M1.

- [ ] Add an Iced example using the same presentation document and validation rules.
- [ ] Repeat the development tool's initial request, relative refinement, undo and rendered verification session in Iced.
- [ ] Repeat manual-only saves and alternating manual/development tool presentation-file edits in Iced.
- [ ] Reuse the core without importing egui types into it.
- [ ] Declare unsupported properties and framework-specific extensions explicitly.
- [ ] Run shared reload scenarios, rejection/recovery and restoration of valid saved values after a fresh launch against both adapters. Tool-managed preview/save/conflict handling remains M3.

**Exit gate:** the same saved edit updates both real examples with no Rust compile for supported fields. No promise of pixel-identical rendering. Document differences and integration effort.

## M3: Editing controls and save workflow

**Depends on:** M2. A manual visual editor is optional and can follow later.

- [ ] Expose typed editing controls for discovery, inspection, batched edits and diagnostics, reusing existing protocols where practical.
- [ ] Reject stale expected revisions; distinguish accepted updates from verified rendered results.
- [ ] Protect intervening manual edits from stale development tool edits and tool-managed undo.
- [ ] Separate temporary preview, apply, save, revert and undo.
- [ ] Save through validated atomic replacement and detect external edits before overwriting them.
- [ ] Surface which connected or watched application accepted each document revision.
- [ ] Select application-provided loading, empty, populated and error fixtures.
- [ ] Reuse existing inspection capabilities where suitable; add only missing metadata.

**Exit gate:** the development tool can inspect, edit, verify, refine, undo and save on both examples. A saved design survives a fresh launch; preview and save errors are visible; concurrent changes produce an explicit conflict. Any manual editor uses the same contract and does not simulate a different framework's widgets.

## M4: Existing-app pilot and alpha

**Depends on:** M3 and agreement on the pilot's source lane.

- [ ] Trial one ArtCraft launcher settings screen in an isolated, reconciled worktree.
- [ ] Keep application actions and documents owned by the launcher; use fixtures for preview-only states.
- [ ] Verify the normal build uses the same accepted presentation values.
- [ ] Confirm developer editing facilities are disabled in normal production builds.
- [ ] Publish integration notes, adapter support matrix and measured limitations.
- [ ] Decide whether an alpha package is useful and obtain release approval before publishing it.

**Exit gate:** evidence from a real application, rather than just sample screens. The pilot does not imply suite-wide adoption.

## Later, after the alpha evidence

- Slint integration that reuses its live preview instead of rebuilding its interpreter.
- Other adapters selected by demand and demonstrated maintainability: GPUI, GTK, Floem, Dioxus or others.
- Integrate the code hot-patching or rebuild path selected by M0, supporting both manual and development tool Rust-source edits with measured compile/update latency.
- Richer layout composition, widget picking and source navigation where adapters can support them.
- Optional manual visual editor, plus additional editor and development-tool integrations over the proven contract.
- macOS, Linux and browser/Wasm validation, each reported separately from Windows.

## Explicitly outside the first release

A new renderer, a replacement Rust compiler, arbitrary source rewriting, a universal widget language, remote collaboration and automatic conversion of arbitrary application screens are outside the initial scope. New behaviour and new component types continue to need Rust builds.
