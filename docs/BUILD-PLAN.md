# Build plan

Status: implementation plan only. No Cargo workspace or executable exists yet.

Work proceeds in dependency order. Each work package should be small enough to review independently. M0 can shrink or replace later packages if the existing-tools evaluation finds a simpler route.

## WP0: Reuse and scope decision

**Milestone:** M0. **Dependencies:** none.

Read the [existing-tools review](EXISTING-TOOLS.md), then make minimal practical evaluations of native-theme, upstream egui inspection and the relevant hot-patching options. Record exact versions and whether each item was documented, compiled, exercised or blocked. Check licence compatibility before adopting code.

Check the target application dependency graph before treating hot-patching as a fix: the inspected launcher places UI in a separate workspace crate. A tool that patches only the executable crate may not cover those edits.

Deliver a decision record with the concrete gap, chosen dependencies and licence decision. Start implementation only after that record establishes value beyond the existing tools. A negative result is useful and should be recorded.

## WP1: Shared presentation loader

**Milestone:** M1. **Dependencies:** WP0.

Create the smallest framework-independent crate that can load the agreed document, validate types and ranges, publish a revision and retain the previous valid snapshot. Avoid a new general-purpose schema if a reusable model meets the need.

Acceptance checks:

- A valid edit produces one accepted snapshot.
- A syntax error, missing required value, unsupported schema or out-of-range property preserves the last accepted snapshot and returns a useful diagnostic.
- Incomplete writes and atomic replacement saves recover after the next valid document.
- A missing or invalid initial file uses the example's declared bundled baseline, reports the reason and does not write a replacement file.
- Deleting a loaded file retains the accepted revision; recreating a valid file recovers. Manual reload works, with a bounded polling fallback exercised if used.
- An unknown or unsupported targeted property rejects the whole candidate for that app, without partial application or an advanced accepted revision.
- The core has no egui or Iced dependency.

Use focused unit tests for these failure cases. The example's declared baseline is a deliberate startup state, with load failures visible rather than hidden behind a default theme.

## WP2: Native egui example

**Milestone:** M1. **Dependencies:** WP1.

Build a small settings screen with a text field, counter and scrollable content. Register a semantic colour, a spacing value, a font size and a sidebar width. Use actual egui widgets with stable identities. Integrate the reload event into the existing redraw mechanism.

Acceptance checks:

- Each registered value changes visibly in the same process after a file edit.
- The process ID remains unchanged and no Cargo/compiler invocation occurs during the data-edit sequence.
- The counter, entered text and scroll state survive; record focus behaviour explicitly.
- Invalid input leaves the previous appearance visible with a diagnostic.
- Turning off development reload leaves a working screen using the accepted bundled or configured values.

For timing, collect 30 warm edits. Record machine, OS, toolkit versions and renderer. Measure from the completed save to the first frame displaying the accepted revision. Report median, p95 and failures. Target p95 below 250 ms; do not use file-notification or acknowledgement time as a substitute for a visible frame.

## WP3: Iced example and adapter contract

**Milestone:** M2. **Dependencies:** WP2.

Implement an equivalent screen in Iced. Use the same document and core validation, with explicit mappings for the supported fields. Framework-specific conversions belong in the adapters.

Acceptance checks:

- The shared data-edit sequence works in both examples without compiling Rust.
- Each app retains its own state and real rendering.
- Unsupported properties are reported clearly, including which adapter rejected them.
- Rejection retains the complete previous snapshot and accepted revision for that app; another adapter's success is reported independently.
- Valid external file saves reload in both apps, and both restore the saved supported values after a fresh launch. Editor-managed saves and conflicts remain WP4.
- Changes required in the core are described before its interface is treated as reusable.

Deliver an adapter guide with registration, redraw, thread, capability and version requirements. This is the first evidence gate for a cross-framework implementation.

## WP4: Common editor and persistence

**Milestone:** M3. **Dependencies:** WP3.

Build a small editor around the capabilities actually exposed by both examples. Start with property controls, reset, diagnostics, revision feedback, preview and explicit save. Follow with undo/revert and fixture selection. Reuse upstream inspection for observation or input where it fits; property editing still needs application registration.

Acceptance checks:

- Unsaved preview can be reverted; save survives a fresh process launch.
- Changes made externally after loading are detected before save and cannot be silently overwritten.
- An unwritable file or failed replacement reports failure and keeps the previous file intact.
- Each example reports which revision it accepted, so a successful file save is not mistaken for successful application.
- Fixture changes affect only sample state, and cannot invoke real application actions.

Transport and editor technology choices follow the smallest workable design. There is no requirement to build networking, remote discovery or a plugin host for the first editor.

## WP5: Existing-app pilot and alpha decision

**Milestone:** M4. **Dependencies:** WP4 and a reconciled application worktree.

Inventory one launcher settings screen and identify which values can use the proven contract. Read its current contribution rules and active work before editing. Use the existing source repository, preserve concurrent work and keep the integration behind an explicit development option.

Acceptance checks:

- The screen uses its existing production components, with appearance values exposed through the adapter.
- Live edits preserve real application state and do not perform document or installation actions.
- The normal build reproduces saved values without the editor running.
- The rollback is a small removable integration, and the pilot does not require migration of the whole suite.

Record real-run evidence separately from samples. Alpha packaging, upstream proposals and releases are later decisions, not implied by completing this plan.

## First implementation session

1. Complete WP0 and record the reuse decision.
2. Select compatible pinned versions and the code licence.
3. Implement WP1 and WP2 only, with the smallest sample and meaningful failure checks.
4. Record what actually runs and what remains unproved.
5. Continue to Iced before expanding the editor or promising framework coverage.

On the originating Windows machine, use one Cargo process at a time, target the affected package and use `-j 8`. Do not run workspace-wide local builds or local CI. No builds are required for this documentation-only setup.
