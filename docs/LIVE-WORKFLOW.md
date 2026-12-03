# Live editing workflow

Keep the real application running, edit supported presentation values and see the result after saving. Use your normal editor or a compatible development tool. No particular authoring client is required.

## First example

1. Start `rust-ui-live-demo` and open the settings path printed in its window.
2. Type a workspace name, increase the counter and scroll the sample content.
3. Save a different sidebar width, spacing, font size or colour.
4. Check the updated window, revision and preserved state.
5. Refine the values, or use your editor's undo and save again.

All example fields are required. Unknown properties, unsupported versions, invalid colours and out-of-range numbers reject the complete candidate. The last valid settings remain visible during incomplete saves or a missing file. Fix the file and save again to recover.

These changes persist to the development settings file. Temporary runtime previews and tool-managed undo are later work.

## Presentation files and Rust source

| Edited content | Current or planned behaviour |
| --- | --- |
| Supported values in `live.json` | Validate and reload in the same process |
| `.rs` source | Compilation still required; no source watcher or hot-patching backend implemented |
| New types, dependencies and unsupported changes | Rebuild as required |

Existing code hot-patching tools remain on the roadmap. A fast presentation reload is not evidence of compilation-free Rust editing. See the [existing-tools review](EXISTING-TOOLS.md).

## Feedback and timing

The window shows accepted revision, process ID and any load error. Inspect the actual result: a successful file write alone does not prove it was rendered.

For direct checks, supply `--status-file .local/status.json`. Read its accepted values, revision, layout geometry and diagnostics without driving the screen. The `observation: egui_layout_pass` field means the app built a UI pass from those settings, not that a screenshot or physical display was verified. Computer use is not a dependency.

The intended presentation edit-to-frame target is p95 below 250 ms over 30 warm edits on a named machine. It remains a target until measured. Polling interval or acknowledgement time is not rendered-frame latency. Any external tool's instruction and transport time is measured separately.

## Later controls

A typed interface can expose discovery, inspection, batched preview, verification, revert and save. Reuse existing inspection protocols where suitable. Manual editing must continue without a connected tool.

Expected-revision checks must prevent stale updates or tool-managed undo from overwriting newer manual edits. A failed property rejects the complete batch for that app. Saved values must survive a normal launch without a development server. A separate visual editor is optional.
