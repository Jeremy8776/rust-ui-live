# Decision 0004: ordered live updates and bounded recovery

3 December 2026. Implemented for the native Rust runner. The managed patch adapter is opt-in and qualified on the Windows egui sample only.

## Update procedure

| Step | Success | Unsupported or failure |
| --- | --- | --- |
| Runtime presentation data | Host validates and redraws in the same process | Invalid values retain the last valid document and host diagnostics. Rust source is not automatically converted to settings. |
| Eligible code patch, when enabled | Compile a patch; require a newer captured frame with a higher patch count and the same app PID | Skip incompatible edits. On compiler error, supervisor exit, app exit or acknowledgement timeout, disable patching for this run and move to a normal build. |
| Normal targeted build | Stage a new executable before closing the old app | Keep a responsive old app. Show the error and wait for a corrected save; repeating a known invalid build would not help. |
| Restart with host restoration | Require an owned session and an app observation/frame before accepting startup | Unsaved presentation previews defer replacement. An unresponsive app is left for inspection rather than killed or taken over. |
| Sample cold start | If sample startup exits, back up state and retry once without optional restoration | Custom hosts are not assumed to support cold starts or a particular state format. |
| Last verified executable | If a new executable cannot start, attempt the last verified on-disk version | Try each recovery once. If recovery exits, wait for a corrected save instead of looping. In-memory-only patches are not preserved in the backup executable. |

An initial build failure also leaves the runner watching, so fixing and saving source can recover without restarting the tool. Decisions are printed and appended to the private run directory's `updates.jsonl`; compilation and host diagnostics are in `build.log`, `hotpatch.log` and `app.log`. Runtime-data validation remains the host runtime's responsibility.

## Controlling the patcher

DX normally watches source and applies patches independently. A second watcher checking those same files cannot reliably intercept an incompatible edit before DX sees it.

The managed adapter therefore builds a private compiler snapshot of the known sample workspace. Users and LLMs still edit the real source. The runner captures build inputs, checks eligible changes, and copies only accepted edits to that snapshot. It is generated build input, not a component-authoring stage or a second source of truth.

The parser compares declarations with function and method bodies removed. Existing Rust files within the egui binary's source may qualify. Added/deleted files, type definitions, signatures, imports, local item declarations, build configuration, external assets and library-crate changes use rebuild/restart. Invalid/incomplete Rust also skips patching. A patch requires a live captured-frame acknowledgement, not just a compiler log claiming success.

The runner owns the patch supervisor and compiler descendants. Before starting a fallback Cargo build, it stops those processes while preserving the identified preview app and its descendants. Shutdown is bounded; failure to stop an owned compiler refuses a competing build. Attached processes are tracked by PID and start time. Session ownership is checked before app closure or removal of a dead app's stale manifest.

## Boundaries

- `--experimental-hotpatch` enables the adapter. Default execution and `--restart-only` use the native rebuild path.
- Update, 6 December 2026: the adapter also covers the `egui-library` sample, whose UI is in a library crate, and bodies inside a `rust_ui_live_hot::boundaries!` block count as function bodies. See the [record](../validation/2026-12-06-library-boundaries.md).
- The adapter currently targets the Windows egui sample and the measured dx 0.7 CLI. It does not provide universal application/library support. Missing tools and unsupported host/platform combinations fall through automatically.
- DX 0.7 splits app arguments on whitespace. The adapter declines paths/arguments requiring quoting and uses native rebuild instead. It uses locked offline builds and one Cargo build process at a time, with eight jobs.
- The syntax gate catches declared structural changes; it is not an ABI or memory-safety proof. Macro expansion, retained closure/local state and the Windows stack-probe issue still require backend qualification. The opt-in flag remains necessary.
- A failed patch disables that backend for the remainder of the run. A fresh run can try it again. This prevents repeatedly retrying a failed backend on every save.
- General application state still belongs to the host. Sample cold starts preserve the preceding state file in `state-before-cold-*.json` before new telemetry can replace it. No real application documents are migrated or reset.

See [validation](../validation/2026-12-03-ordered-fallbacks.md) and [the live workflow](../LIVE-WORKFLOW.md).
