# Live Rust UI development

Edit the real application's UI source in its existing location, save, and see the running preview update. Keep the window, input, selection and scroll state where the backend supports it. Compilation errors should leave the last working preview visible and show actionable diagnostics. No separate draft, visual-authoring tool or code promotion step belongs in this loop.

## Three update paths

1. **Runtime data reload:** registered colours, spacing, font sizes, text and visibility reload without compilation. This is implemented for the egui and Iced examples. Invalid saves retain the last valid document.
2. **Code hot-patching:** compile an incremental Rust patch and update function bodies in the running process. The optional egui Subsecond integration is implemented and has earlier Windows measurements. It is experimental. Some stack frames can crash it, and so can a type change that reaches dx without the managed runner, which sends such edits to a rebuild. It needs Windows and a configured source directory for your own app ([guide](LIBRARY-HOTPATCH.md)). See [decision 0002](decisions/0002-code-hotpatch-and-frame-verification.md).
3. **Rebuild/restart:** compile the affected package, retain the old process on build failure, then restart after success. The native `dev` runner implements this today. The examples restore sample input; arbitrary hosts must implement their own state restoration. The managed Windows egui adapter now falls through to this path when a patch is ineligible, fails or times out. After an ineligible edit, or an error in the code that Cargo confirms, it resumes patching once a build has succeeded and the app has restarted. Invalid Rust waits for the next save. Missing tools and unsupported hosts also use this path. See [decision 0004](decisions/0004-ordered-live-update-fallbacks.md) for the full ordered recovery procedure.

The CLI's inspect/preview/undo/save operations remain optional development controls over runtime data. They are not the source-authoring workflow.

## Broad toolkit coverage

Use a common development runner with explicit per-toolkit capabilities and backend choices. Keep the actual application's components and logic. Each adapter must define its update boundary, repaint/view refresh, state restoration and optional frame capture. Use a framework's own live-preview facilities where suitable, rather than imposing a new widget language.

The current examples establish runtime-data reload and rebuild/restart for egui and Iced. Only egui has experimental Rust hot-patching and frame capture. Slint, GPUI, GTK and other toolkits are future qualification work, not implemented support. A framework-independent core alone does not establish universal support.

See [the review](LIVE-DEVELOPMENT-REVIEW.md), [roadmap](../ROADMAP.md), [integration](INTEGRATION.md) and [protocol](PROTOCOL.md).
