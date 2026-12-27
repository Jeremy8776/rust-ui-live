# Direct editing and persistence

Applications opt in with a local session manifest. There is no listener without that option. The runtime binds an ephemeral loopback TCP port, generates a random token and writes the manifest with create-new semantics. An existing manifest is never overwritten. A normal close removes only the manifest belonging to that runtime.

The CLI reads the private manifest and sends one bounded, newline-terminated JSON request per connection. Protocol version 1 supports inspect, describe, preview, undo, revert, save, close and capture. Capture and the response fields `frame` and `frame_error` are additive; older hosts reject `capture`. Requests with an invalid token receive no application state. Keep manifests private and do not commit them. On Unix they are created with mode 0600; Windows uses the parent directory's inherited permissions.

The read-only requests, inspect and describe, do not make the app redraw, so a client can poll with them.

## Frames

Hosts can capture the frame they have just painted. The egui sample captures at startup, after each accepted presentation revision, after each applied code patch and on request. The runtime stores numbered PNGs in `<manifest name>.frames/` beside the manifest, keeps the newest 32 and continues numbering after a restart. Every response carries the latest `frame`: sequence, path, previous path, size, process, capture time, `ui_revision`, `patch` count and `reason`. If a captured frame could not be stored, the response has a `frame_error` with the reason.

`capture` asks the host for its next frame. `rust-ui-live frame --session PATH --capture` sends it, waits for a newer frame, and prints an exact pixel diff against the previous one, with changed-pixel count and bounds. It also writes a magenta-on-grey diff image beside the frame. Use `--after SEQ` to wait for the frame after a known one, for example after saving a source file. These frames are the app's own rendering, read back from its graphics context. They are not a measurement of the physical display. Keep frame folders private, like manifests.

## Revisions

`state.revision` is the optimistic concurrency token for all modifying requests. An external file change or diagnostic can advance it even when accepted values remain unchanged. Missing/stale revisions reject the command.

`state.accepted_revision` advances only when effective valid values change. This separates an invalid save from acceptance of new presentation values.

`observation` is the application's latest report and can lag the state in a command response. Wait until its `ui_revision` matches `state.revision` when verifying a change. egui reports a completed layout pass; Iced reports view construction. Neither means a physical display or screenshot was verified.

## Editing

Preview batches merge into current effective values, validate completely and remain temporary. Unknown properties, invalid types or out-of-range values reject the batch. So does a preview whose saved file would exceed the 128 KiB file limit. Up to 100 unsaved edits can be undone. Undo is independent of the code editor's history.

Save stages a complete valid document beside the destination, flushes it, rechecks the observed disk bytes and replaces the file. Existing file permissions are preserved. Read-only destinations fail without losing the old file or the preview. Save is also refused while the file on disk is invalid, so a half-typed hand edit is not overwritten; revert the preview, then fix the file. Successful save clears preview history. Revert discards the unsaved preview and returns to the current file.

An external edit during a preview creates a conflict. Further preview, undo and save are blocked until revert. A stale client cannot overwrite another client's accepted edit. Exact disk-byte comparison also notices formatting-only manual edits.

The check and rename are not a single transaction with arbitrary external editors. A non-cooperating writer can race the final check. For stronger guarantees, integrate all writers through one owner or use a host-specific transactional persistence layer. Do not advertise this API as a database transaction.

Close refuses an unsaved preview. The host must consume `Runtime::close_requested()` to close its window; the two examples implement this.

## File and request limits

Presentation files are bounded at 128 KiB. RPC messages are bounded at 256 KiB, with short socket timeouts and bounded work per worker tick. A response too large to send arrives trimmed, with `ok: false` and an error that says so. Its request may already have taken effect, so check `state.revision` before repeating it. Local file errors preserve the last valid snapshot. No API executes arbitrary code or business actions.
