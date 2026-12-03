# Proposed architecture

Status: mixed implementation and design, 3 December 2026. The first core loader and native egui sample are implemented. Broader adapters and typed editing controls below remain proposed. See [decision 0001](decisions/0001-small-file-driven-proof.md) and the [validation record](validation/2026-12-03-first-slice.md).

## Data-driven presentation inside the real app

The application remains responsible for constructing its interface. It reads registered presentation values instead of embedding every editable value directly in Rust. Updating those values does not change executable code.

```mermaid
flowchart LR
    Edit[Normal editor or compatible tool] -->|save| File[Presentation document]
    File --> Core[Shared validation and reload core]
    Core --> Egui[egui adapter]
    Core --> Iced[Iced adapter]
    Egui --> AppA[Real egui application]
    Iced --> AppB[Real Iced application]
    AppA -. accepted revision and diagnostics .-> Edit
    AppB -. accepted revision and diagnostics .-> Edit
```

M1 uses file saves, validation diagnostics and optional machine-readable status. The status report identifies a completed egui layout pass; it does not claim pixel-level rendering verification. Neither edits nor direct status reads need computer use. A richer structured control interface follows in M3. See the [live workflow](LIVE-WORKFLOW.md).

## Boundaries

| Component | Owns | Does not own |
| --- | --- | --- |
| Shared core | Document versioning, validation, revisions, loading, last valid snapshot and change events | Framework widget or renderer types |
| Adapter | Mapping supported values to its framework; notifying its UI loop; capabilities and diagnostics | Business logic or application documents |
| App registration | Editable property IDs, bounds, stable component IDs and fixture entry points | A second copy of the underlying widgets |
| Editing controls | Property discovery, batched changes, revision checks, verification feedback, undo and explicit save | Model hosting, a new chat application or arbitrary source mutation |
| Optional editor | Manual controls over the same exposed properties and editing contract | A separate copy of the state or persistence rules |
| Optional build integration | Starting or reporting a supported external build/hot-patch workflow | Implementing a new compiler or promising compilation-free code changes |

The first packages are `rust-ui-live-core` and `rust-ui-live-demo`. Future adapter packages and an optional tool bridge follow only as needed. A manual visual editor is optional. Keep framework dependencies out of the core.

## Document and property contract

Decide how to reuse native-theme in M0 before freezing a parallel token schema. A small outer document may still be needed for application-specific layout properties and preview selection.

The initial contract should include a schema version, typed values, stable property IDs and explicit units. Adapter capabilities must identify support, bounds and any lossy mapping. A property targeted at an app but unknown or unsupported by its registration rejects the whole candidate revision for that app. Keep its previous accepted revision and report the property; do not partially apply by default. Each app reports its own accepted revision, since another adapter may accept the same candidate.

Use semantic roles for portable appearance values, with namespaced extensions for framework-specific behaviour. Do not assume a radius, font size or spacing value produces identical geometry in every toolkit. Font family and asset replacement can be deferred; start with a known bundled font and adjustable size.

Layout exposure is explicit. A registered sidebar width can change live; arbitrary Rust control flow that creates a sidebar cannot be inferred or rewritten. Complex custom drawing needs its own integration.

## Reload and state

Read and parse outside the UI loop where practical. Treat file events as prompts to reload the complete document. Validate a candidate fully, then publish one immutable snapshot and request a framework redraw. On failure retain the prior snapshot and report the offending field or parse location.

The adapter should apply changes on the framework's expected thread. Do not rebuild application state when presentation changes. Use stable widget IDs where required. Prove state preservation using text input, a counter and scroll state rather than assuming it follows from reload.

Watching must cope with editor temporary files, rename replacement, bursts and deletions. Provide a manual reload path and a bounded polling fallback if notification support proves unreliable. In the examples, a missing or invalid initial file leaves an explicit bundled baseline visible with a diagnostic; do not create or overwrite the external file. Deleting a file after a successful load retains the last accepted revision and reports the absence. A later valid save recovers automatically. Distinguish these states from unsupported schema versions.

## Preview, persistence and ownership

M1 reads live presentation values from the file, using the declared bundled baseline when no valid initial document is available. Development tool file edits persist to development configuration and can be reversed through a checkpoint or diff. M3 introduces separate preview overrides, which remain temporary until saved. Saving validates again, checks the original file hash/revision and uses atomic replacement appropriate to the OS. A concurrent external edit creates a conflict, not silent data loss. Undo affects editing history, not arbitrary application actions.

Preview fixtures are registered by the application and use isolated sample state. Switching fixtures must not overwrite real documents or trigger real installation, purchase or network actions. State reset for a selected fixture is deliberate and separate from preserving state during an appearance edit.

Normal builds must use the same resolved presentation data, whether bundled or loaded according to the app's existing policy. They do not include the developer editor, watcher or control endpoint by default. A normal launch must never depend on a development server.

## Integration strategy and unresolved choices

M1 uses file edits with existing inspection and observation where suitable. Introduce a new endpoint only when structured development tool control needs it; prefer an upstream protocol if it meets the need. M3 requires expected-revision checks for batched edits and distinct accepted/rendered feedback. Any new control endpoint would be explicit, local-only by default and disabled in normal builds.

The adapter contract must be exercised in Iced before being considered stable. M0 also decides dependency versions, licence compatibility and whether native-theme is used directly, through conversion, or only as a reference. Broader platform support, code hot-patching and generic layout composition each need their own evidence before becoming commitments.
