# Direct editing and persistence

Applications opt in with a local session manifest. There is no listener without that option. The runtime binds an ephemeral loopback TCP port, generates a random token and writes the manifest with create-new semantics. An existing manifest is never overwritten. A normal close removes only the manifest belonging to that runtime.

The CLI reads the private manifest and sends one bounded, newline-terminated JSON request per connection. Protocol version 1 supports inspect, describe, preview, undo, revert, save and close. Requests with an invalid token receive no application state. Keep manifests private and do not commit them. On Unix they are created with mode 0600; Windows uses the parent directory's inherited permissions.

## Revisions

`state.revision` is the optimistic concurrency token for all modifying requests. An external file change or diagnostic can advance it even when accepted values remain unchanged. Missing/stale revisions reject the command.

`state.accepted_revision` advances only when effective valid values change. This separates an invalid save from acceptance of new presentation values.

`observation` is the application's latest report and can lag the state in a command response. Wait until its `ui_revision` matches `state.revision` when verifying a change. egui reports a completed layout pass; Iced reports view construction. Neither means a physical display or screenshot was verified.

## Editing

Preview batches merge into current effective values, validate completely and remain temporary. Unknown properties, invalid types or out-of-range values reject the batch. Up to 100 unsaved edits can be undone. Undo is independent of the code editor's history.

Save stages a complete valid document beside the destination, flushes it, rechecks the observed disk bytes and replaces the file. Existing file permissions are preserved. Read-only destinations fail without losing the old file or the preview. Successful save clears preview history. Revert discards the unsaved preview and returns to the current file.

An external edit during a preview creates a conflict. Further preview, undo and save are blocked until revert. A stale client cannot overwrite another client's accepted edit. Exact disk-byte comparison also notices formatting-only manual edits.

The check and rename are not a single transaction with arbitrary external editors. A non-cooperating writer can race the final check. For stronger guarantees, integrate all writers through one owner or use a host-specific transactional persistence layer. Do not advertise this API as a database transaction.

Close refuses an unsaved preview. The host must consume `Runtime::close_requested()` to close its window; the two examples implement this.

## File and request limits

Presentation files are bounded at 128 KiB. RPC messages are bounded at 256 KiB, with short socket timeouts and bounded work per worker tick. Local file errors preserve the last valid snapshot. No API executes arbitrary code or business actions.
