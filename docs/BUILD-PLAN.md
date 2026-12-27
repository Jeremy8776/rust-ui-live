# Build plan and implementation record

The bounded first version is working. Use the [README](../README.md) for current commands, [protocol](PROTOCOL.md) for editing semantics and [validation](validation/2026-12-03-v01.md) for completed checks.

## WP0: Reuse and scope decision

Selected existing egui/eframe, Iced, serde/serde_json and OS randomness. Built the missing generic editing/persistence layer. The selected Rust-code update backend is Cargo build/restart with failure recovery. Optional egui Subsecond hot-patching and frame capture were subsequently prototyped; see decision 0002. The managed ordered fallback procedure is now implemented in decision 0004; broader toolkit and patch safety qualification remain open. The design workbench was withdrawn in decision 0003. Source assessments are not presented as runtime comparisons.

## WP1: Shared presentation loader

Implemented typed registration, bounded reads, version/type/range validation, whole-candidate rejection, missing-file baseline, last-valid recovery and explicit reload. Tests cover deletion, invalid/partial/replacement saves and oversized data.

## WP2: Native egui example

Implemented actual widgets with live styling, text, visibility and fixture controls. The CPU layout/state test and native direct-API smoke check cover preservation, revisions, editing and recovery. Accepted values and app-observed layout are reported separately.

## WP3: Iced example and adapter contract

Implemented the same document and editing runtime in a real Iced app with the tiny-skia backend. Native smoke checks cover the same edit sequence and fresh-launch restoration. Its observation is labelled view construction rather than pixel-level evidence.

## WP4: Editing controls and persistence

Implemented describe, inspect, atomic preview batches, undo, revert, save and close with expected revisions. Concurrent clients, manual conflicts, invalid batches and read-only save failures are tested. Portable filesystem conflict checks have the [documented final-check race](PROTOCOL.md) with non-cooperating editors.

## WP5: Existing-app pilot and alpha decision

The pilot issue is closed. Trials ran the launcher's real UI in an [isolated wrapper](validation/2026-12-03-portable-runner.md) and in a [private copy](validation/2026-12-26-configured-apps.md). Adoption by the launcher is still separate work. A reconciled ArtCraft source lane and its current contribution rules must be inspected before integration. No installed Craft app or other source repository has been modified by this tool's implementation. Signed/package publication remains a separate action.

## Resource limits

Local verification uses one targeted Cargo process at a time with `-j 8`, without workspace-wide builds or local CI. Targets stay separate from active ArtCraft builds. Native checks use direct APIs and local status rather than computer use.
