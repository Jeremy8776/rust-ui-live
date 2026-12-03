# Rust UI Live review

Historical review before the ordered fallback implementation. The supervisor and bounded recovery gaps below have since been addressed for the native runner and opt-in Windows egui sample; see [decision 0004](decisions/0004-ordered-live-update-fallbacks.md). Broader patch safety and toolkit qualification remain open.

3 December 2026. Reviewed local source at `cdc369ca318a24599462d6fa352d8889975b3e3f` and the subsequent uncommitted cleanup. The existing launcher trial modification was preserved. No push, release or application installation was performed.

## Fit to the goal

The goal is sound: edit the real Rust UI, save, and see a running application update while retaining useful development state. A separate design canvas, duplicate component draft and source-promotion step add friction to that loop. They have been removed from the active checkout.

The project has useful foundations: a toolkit-independent runtime, egui and Iced examples, failed-build recovery, sample-state restoration and optional egui hot-patching with captured-frame verification. It does not yet deliver the same live source-editing experience across Rust GUI packages.

## Safety findings

**[P1] Incompatible type changes can reach the running process.** `examples/egui-preview/src/hotpatch.rs:16` connects directly to the external patch stream; the call at line 34 applies the current function through Subsecond. There is no local layout/signature compatibility gate. Adding a field to `Preview` while live patching is a concrete trigger already recorded in decision 0002: new code accesses an old object using the new layout and can abort. Keep the mode experimental. Before making it the normal workflow, gate incompatible changes before patch delivery and rebuild/restart with an explicit restoration policy. Restarting only after a crash cannot protect in-memory state. [Upstream Subsecond layout limitations](https://docs.rs/subsecond/0.7.10/subsecond/#struct-layout-and-alignment).

**[P1] The Windows stack-frame failure remains a backend blocker.** The prior probe in decision 0002 records crashes when patched functions need `__chkstk`. The package's `opt-level = 1` is a mitigation, not proof that every patched function is safe. Qualify an upstream fix or a backend that handles this before promising general Windows source hot reload. This review did not deliberately repeat a crashing edit.

## Product and architecture gaps

**UI library crates remain unqualified.** Decision 0002 records a library edit failing compiler replay; decision 0003's later source investigation suggests workspace support exists under some conditions, but does not supply runtime qualification. A fresh binary-only component draft concealed that constraint. Test real UI libraries directly, including warm-cache startup, generic helpers and path versus Git dependencies. Do not require production code to move into a special authoring crate. The sample card is now back in the egui binary and dispatched through its hot-patch hook. [Pinned upstream workspace caveat](https://docs.rs/subsecond/0.7.10/subsecond/#workspace-support).

**There is no unified backend supervisor.** `crates/cli/src/dev.rs:41` checks a child and then uses Cargo build/restart. `crates/cli/src/dev/process.rs:250` stops when the child exits. The optional Subsecond session is launched separately. Next implement one runner with explicit hot-patch/rebuild modes, diagnostics, capability reporting and restart fallback; avoid competing watchers and concurrent Cargo builds.

**A generic core is not universal toolkit support.** Iced's `view` at `examples/iced-preview/src/main.rs:128` has no equivalent code-patch hook or frame capture. Its data reload and restart path work, but do not establish live source patching. Add and qualify adapters individually. Where a toolkit already supplies live tooling, integrate it: [Slint's application preview](https://docs.slint.dev/latest/docs/slint/guide/tooling/live-preview/) reloads UI files while retaining connected properties, callbacks and models. It still needs rebuilds for incompatible Rust-facing API changes.

Rust function hot-patching still compiles changed code. The useful product promise is fast save-to-visible-update, with state retained where safe, rather than zero compilation for arbitrary Rust.

## Changes completed

- Moved the main checkout and linked design checkout into the work drive project folder; repaired Git worktree links and retained both branches, local data and compiler caches.
- Removed the workbench, design registry, promote CLI, lexical function splicer, automatic local commits and the sample-only component library.
- Restored direct sample-component editing; retained presentation reload, optional hot-patching and frame capture.
- Removed obsolete workspace/lockfile/CI package entries, excluded archived worktrees from source watching, and updated the README and roadmap around the actual goal.

## Validation

Validation results are recorded in [the cleanup validation note](validation/2026-12-03-live-workflow-cleanup.md). Older measurements in decisions 0002 and 0003 are labelled historical and must not be presented as fresh qualification of this checkout.

## Next implementation order

1. Make the retained egui backend safe to select and supervise, with incompatible-change handling and recoverable errors.
2. Qualify in-place edits in a real application's UI library crate; measure save-to-frame time and preservation of input, selection and scroll state.
3. Add a second real source hot-reload adapter, then expand the toolkit/platform matrix using native tooling where available.

Acceptance should cover ordinary widget/layout edits, failed compilation, recovery after fixing it, safe type-change restart and state preservation. Report timings separately for runtime data, code patches and full restarts.
