# Rust UI Live

Agent-driven live UI editing for Rust applications, with a shared core and framework adapters.

**Status: planning. No runtime, editor or framework adapter has been implemented or tested yet.**

The primary workflow is: ask your existing agent to change the interface, watch supported changes appear in the running app, then refine or undo them in conversation. The aim is to change appearance and supported layout properties without recompiling Rust for each edit. The preview should use the application's actual widgets and renderer.

For example: "Make the sidebar narrower, increase the spacing between these rows and lighten the background." The agent should discover the editable properties, apply a valid batch, inspect the rendered result and report what changed. See the [agent workflow](docs/AGENT-WORKFLOW.md) for the proposed contract and limitations.

Manual edits in your normal code editor are also a first-class requirement. Saving a supported presentation file should trigger the same reload whether you or an agent edited it. Editing a Rust `.rs` file uses a separate compile-and-update path, with existing hot-patching tools evaluated for compatible changes and a clear rebuild fallback. The editing method does not change whether compilation is needed.

Start with egui, prove the same workflow in Iced, then trial it in an existing application. Other frameworks can join through adapters that declare what they support.

## What changes live?

| Change | Intended approach | Rust compilation? |
| --- | --- | --- |
| Exposed colours, spacing and font sizes | Reload validated presentation data | No, after initial integration |
| Registered panel sizes, alignment and visibility | Read properties in the existing UI code | No, within the exposed controls |
| Loading, empty and error previews | Select application-provided fixtures | No, for fixtures already registered |
| New widgets, Rust logic and unexposed layout | Normal build, optionally assisted by an existing hot-patching tool | Yes |

Each application needs an initial integration and build. This is not an automatic attachment tool for arbitrary existing binaries, and support will vary between frameworks. There is no claim of support for every Rust GUI library.

## Existing tools come first

There is already useful work in this area. The [existing-tools review](docs/EXISTING-TOOLS.md) covers Subsecond, native-theme, egui inspection, egui-thematic, Iced's development tools, Slint, Makepad and hot-lib-reloader.

The proposed contribution is an agent-accessible editing, verification and persistence workflow across supported frameworks. Whether that warrants a new implementation must be established by the first milestone. Integrating with or contributing to existing projects is a valid outcome. A separate visual editor is optional; the agent loop is the first product requirement.

## Read the plan

- [Roadmap](ROADMAP.md): milestones, dependencies and completion gates.
- [Build plan](docs/BUILD-PLAN.md): ordered work packages and acceptance checks.
- [Architecture](docs/ARCHITECTURE.md): proposed boundaries and data flow.
- [Agent workflow](docs/AGENT-WORKFLOW.md): command, live edit, verification, undo and save.
- [Existing tools](docs/EXISTING-TOOLS.md): dated, source-linked comparison and reuse decisions.
- [Contributing](CONTRIBUTING.md): how to work on this repository.
- [Tracked work](https://github.com/Jeremy8776/rust-ui-live/issues): six ordered work packages across five milestones.

## First demonstrable result

Launch one small egui settings screen and ask an existing agent to change its colour, spacing, font size and panel width through a presentation file. Watch the same process update, then ask for a further adjustment and an undo. A counter, text field and scroll position should survive. A malformed file should leave the last valid UI visible and report a useful error. The agent must verify the visible result rather than just report a successful file write.

Record prompt-to-result time separately from edit-to-visible latency before building more tooling. Repeat the same contract with Iced before describing the implementation as cross-framework. The first proof can use the agent's normal file tools and existing inspection facilities; a new agent or model provider is not required.

## Project boundaries

Rust UI Live is an independent personal project. ArtCraft is a proposed pilot, with no current integration, affiliation or upstream commitment. Existing applications retain their framework, widgets, document ownership and business logic.

No installation instructions are supplied yet because there is no working package. The licence for future code must be selected before accepting code contributions or publishing crates; this repository currently makes no open-source licence grant.
