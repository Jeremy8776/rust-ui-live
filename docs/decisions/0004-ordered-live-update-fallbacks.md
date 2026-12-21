# Decision 0004: ordered live updates and bounded recovery

3 December 2026. Implemented for the native Rust runner. The managed patch adapter is opt-in and qualified on the Windows egui sample only.

## Update procedure

| Step | Success | Unsupported or failure |
| --- | --- | --- |
| Runtime presentation data | Host validates and redraws in the same process | Invalid values retain the last valid document and host diagnostics. Rust source is not automatically converted to settings. |
| Eligible code patch, when enabled | Compile a patch; require a newer captured frame with a higher patch count and the same app PID | Invalid Rust: keep the session and wait for the next save. Valid but ineligible: rebuild and restart, then start a new patch session. Compiler error, supervisor exit, app exit or acknowledgement timeout: disable patching for this run and move to a normal build. |
| Normal targeted build | Stage a new executable before closing the old app | Keep a responsive old app. Show the error and wait for a corrected save; repeating a known invalid build would not help. |
| Restart with host restoration | Require an owned session and an app observation/frame before accepting startup | Unsaved presentation previews defer replacement. An unresponsive app is left for inspection rather than killed or taken over. |
| Sample cold start | If sample startup exits, back up state and retry once without optional restoration | Custom hosts are not assumed to support cold starts or a particular state format. |
| Last verified executable | If a new executable cannot start, attempt the last verified on-disk version | Try each recovery once. If recovery exits, wait for a corrected save instead of looping. In-memory-only patches are not preserved in the backup executable. |

An initial build failure also leaves the runner watching, so fixing and saving source can recover without restarting the tool. Decisions are printed and appended to the private run directory's `updates.jsonl`; compilation and host diagnostics are in `build.log`, `hotpatch.log` and `app.log`. Runtime-data validation remains the host runtime's responsibility.

## Controlling the patcher

DX normally watches source and applies patches independently. A second watcher checking those same files cannot reliably intercept an incompatible edit before DX sees it.

The managed adapter therefore builds a private compiler snapshot of the known sample workspace. Users and LLMs still edit the real source. The runner captures build inputs, checks eligible changes, and copies only accepted edits to that snapshot. It is generated build input, not a component-authoring stage or a second source of truth.

The parser compares declarations with function and method bodies removed. Existing Rust files within the egui binary's source may qualify. Added/deleted files, type definitions, signatures, imports, local item declarations, build configuration, external assets and library-crate changes use rebuild/restart. Invalid or incomplete Rust waits for the next save. A patch requires a live captured-frame acknowledgement, not just a compiler log claiming success.

The runner owns the patch supervisor and compiler descendants. Before starting a fallback Cargo build, it stops those processes while preserving the identified preview app and its descendants. Shutdown is bounded; failure to stop an owned compiler refuses a competing build. Attached processes are tracked by PID and start time. Session ownership is checked before app closure or removal of a dead app's stale manifest.

## Boundaries

- `--experimental-hotpatch` enables the adapter. Default execution and `--restart-only` use the native rebuild path.
- Update, 6 December 2026: the adapter also covers the `egui-library` sample, whose UI is in a library crate, and bodies inside a `rust_ui_live_hot::boundaries!` block count as function bodies. See the [record](../validation/2026-12-06-library-boundaries.md).
- The adapter currently targets the Windows egui sample and the measured dx 0.7 CLI. It does not provide universal application/library support. Missing tools and unsupported host/platform combinations fall through automatically.
- DX 0.7 splits app arguments on whitespace. The adapter declines paths/arguments requiring quoting and uses native rebuild instead. It uses locked offline builds and one Cargo build process at a time, with eight jobs.
- The syntax gate catches declared structural changes; it is not an ABI or memory-safety proof. Macro expansion, retained closure/local state and the Windows stack-probe issue still require backend qualification. The opt-in flag remains necessary.
- A failed patch disables that backend for the remainder of the run. A fresh run can try it again. This prevents repeatedly retrying a failed backend on every save. See the update below for what no longer counts as a failure.
- General application state still belongs to the host. Sample cold starts preserve the preceding state file in `state-before-cold-*.json` before new telemetry can replace it. No real application documents are migrated or reset.

## Update, 21 December 2026: a rejected edit is not a failed backend

The first version disabled patching for the run after any edit it could not patch, including a half-finished save. The three cases are now separate.

| Case | Action | `updates.jsonl` |
| --- | --- | --- |
| A changed file is not valid Rust | Compile nothing. Keep the app and the patch session. Compare the next save with the source the app is running. | `hotpatch: waiting`, with file, line and column |
| Valid, but not patchable (types, signatures, imports, files, configuration) | Stop the patch compiler, then run a normal build. If it succeeds, close the app under the usual unsaved-preview rule and start a new patch session, which launches the app. | `hotpatch: paused`, later `ready` |
| Backend failure (compiler, timeout, supervisor or app exit) | Disable patching for the run, then rebuild and restart. | `hotpatch: fallback` |

- The order in the second case keeps one Cargo build at a time, and keeps the old app open if the build fails. The cost is a second build by dx, with no window open while it runs. If the new session cannot start, the runner uses the executable it has just built.
- Only syntax counts as invalid. A type error in a function body is found by the patch compiler, so it is still a backend failure and disables patching for the run.
- A `.rs` file outside the sample's own source that never parsed (a fixture or template) does not make the runner wait.
- A new session removes the previous `compiler-snapshot` and `boundaries.json`, so a run directory can be reused. This happens only while the runner holds the directory's lock. A symlink or junction named `compiler-snapshot` is refused and its target is not touched.
- The patch log also carries the app's output. Only dx's own failure messages, directly after its time and level prefix, count as a failed patch.
- An acknowledged patch is reported with its changed pixel count and bounds, compared with a frame captured just before the patch. Zero changed pixels is stated and is not a failure, because a logic-only edit is valid. The comparison cannot tell a patch from other changes in that time, such as typing or animation.
- Known limit: an app that writes to stdout or stderr can exit when its patch compiler is stopped, because dx holds the other end of those pipes. The runner then recovers or restarts it, but an unsaved preview in that app is lost.

See the [record](../validation/2026-12-21-first-run-fixes.md).

See [validation](../validation/2026-12-03-ordered-fallbacks.md) and [the live workflow](../LIVE-WORKFLOW.md).
