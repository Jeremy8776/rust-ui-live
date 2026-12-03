# Existing tools and reuse assessment

This was the initial source review. The current implementation reuses the GUI frameworks and parsers, adds the shared editing layer, and selects Cargo build/restart as its source-update backend. See [the working validation](validation/2026-12-03-v01.md). The later egui hot-patching experiment is recorded in [decision 0002](decisions/0002-code-hotpatch-and-frame-verification.md). This page is an initial source assessment, not the current support matrix.

Source review: 3 December 2026. Scope: primary project documentation and repositories. None of these tools was installed, compiled, benchmarked or exercised as part of this review. Upstream claims require practical validation against chosen versions and the target app.

## What already exists

| Project | Documented overlap | Implication for this plan |
| --- | --- | --- |
| [Subsecond](https://docs.rs/subsecond/0.7.10/subsecond/) | Framework-independent Rust function hot-patching, with external compiler/runner tooling | Evaluate as an optional code-edit backend; do not implement a competing patch engine |
| [native-theme](https://github.com/tiborgats/native-theme) | Shared theme data and connectors for egui, Iced and GPUI, including live theme switching examples | Strongest overlap with the proposed shared appearance model; evaluate reuse before defining another |
| [egui inspection](https://github.com/emilk/egui/blob/main/crates/egui_inspection/README.md) | External tree reading, input, screenshots and window resizing | Reuse observation/control where appropriate; this is not evidence of arbitrary property editing |
| [egui-thematic](https://github.com/matthewjberger/egui-thematic) | In-app theme editing, live preview, persistence and JSON/Rust export | Evaluate adoption or extension for egui editing, rather than duplicating it |
| [Iced 0.14 development tools](https://docs.rs/crate/iced/0.14.0/source/CHANGELOG.md) | Hot reloading, time travel and developer-tool foundations | Inspect the pinned version's path before adding another Iced development runner |
| [Slint live preview](https://docs.slint.dev/latest/docs/slint/guide/tooling/live-preview/) | Reloads UI files inside an app while retaining connected properties, callbacks and models | For Slint, connect to the existing preview workflow rather than replacing it |
| [Makepad](https://github.com/makepad/makepad) | Live-editable UI language and a studio for iterating on its own runtime | Relevant authoring precedent; adopting it would change the application's UI framework |
| [hot-lib-reloader](https://github.com/rksm/hot-lib-reloader-rs) | Reloads compiled Rust libraries; examples include egui and Iced | Alternative integration reference with rebuild and ABI/state constraints |

## Findings that affect the design

**Cross-framework hot-patching already exists.** Subsecond compiles changed code and updates call targets in a running application. This is faster compilation and avoided restart, rather than compilation-free presentation-data editing. Its 0.7.10 documentation limits patching to the executable or "tip" crate. That matters for apps that put UI in a separate library. Confirm the selected version's workspace and platform support before adoption. [Subsecond 0.7.10 documentation](https://docs.rs/subsecond/0.7.10/subsecond/)

**A shared theme model with adapters also exists.** native-theme is a concrete candidate for the appearance layer, not merely inspiration. The reviewed README describes different compiler requirements across its connectors. Measure dependency and version compatibility before assuming it can be dropped into an existing app. It does not establish that our complete editing, app-property and fixture workflow is already provided. [native-theme repository](https://github.com/tiborgats/native-theme)

**Use egui's own inspection where it fits.** Its current protocol exposes accessibility-tree and input operations, not a universal editable layout tree. The older standalone kittest_inspector repository is archived; integration should follow the current upstream location and pinned API rather than stale installation instructions. [Current egui inspection](https://github.com/emilk/egui/blob/main/crates/egui_inspection/README.md), [archived predecessor](https://github.com/rerun-io/kittest_inspector)

**Existing egui theme editing substantially overlaps the proposed editor.** egui-thematic advertises live preview and persistence. Its reviewed README targets egui 0.33, so compatibility with a newer host must be checked rather than inferred. Its documented scope is theme editing, not a common cross-framework layout workflow. [egui-thematic repository](https://github.com/matthewjberger/egui-thematic)

**Some frameworks already solve their own live UI loop.** Slint's interpreter can reload presentation files without a Rust rebuild when the Rust-facing interface stays compatible. Iced and Makepad provide their own development facilities. Their existence changes adapter scope; framework-specific tools should be connected where possible. [Slint documentation](https://docs.slint.dev/latest/docs/slint/guide/tooling/live-preview/), [Iced changelog](https://docs.rs/crate/iced/0.14.0/source/CHANGELOG.md), [Makepad repository](https://github.com/makepad/makepad)

hot-lib-reloader is another existing cross-framework option. It rebuilds a dynamic library and imposes constraints when signatures or shared types change. It should be evaluated as a backend choice, not described as removing Rust compilation. [Project documentation](https://github.com/rksm/hot-lib-reloader-rs)

## Proposed gap, still to validate

The reviewed sources cover important pieces. This review did not establish one ready-made product delivering all of the following across egui and Iced:

- An tool-accessible loop for discovering supported properties, editing, verifying the rendered result, refining and undoing.
- A common tool-accessible editing contract for explicitly registered appearance and application layout properties, with a manual editor optional.
- Reliable preview, save, revert, diagnostics and external-change handling.
- Application-provided states shown with actual application widgets.
- Explicit per-adapter capability and accepted-revision reporting.
- Optional integration with existing Rust hot-patching tools.

This is a scoped search result, not proof that no equivalent exists. Documentation absence is not a negative feature test. Recheck before implementation, and add newly discovered alternatives to this file.

## Build-or-reuse decision gate

Before building the runtime, write a decision record answering:

1. Can native-theme supply the portable appearance model without forcing host upgrades?
2. Can existing theme editors be reused or extended with the required save workflow?
3. Which egui inspection capabilities work on the actual dependency version?
4. What does Iced already expose for inspection, live editing and code reload?
5. Does Subsecond work with the target workspace arrangement, or would integration require a disruptive crate change?
6. Is the remaining gap large enough to justify a separate project?

Apply those questions to the [live editing workflow](LIVE-WORKFLOW.md), now the primary user requirement. A manual visual editor alone does not satisfy that workflow. Existing development tools and inspection tools should be reused before implementing a new development tool interface.

The selected direction is an integration layer for live application development, reusing framework-native tooling where suitable. A separate visual editor and draft-promotion workflow are out of scope. No existing engine or code has been copied into this repository.
