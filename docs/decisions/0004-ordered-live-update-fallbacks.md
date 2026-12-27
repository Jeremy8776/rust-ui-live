# Decision 0004: ordered live updates and bounded recovery

3 December 2026. Implemented for the native Rust runner. The managed patch adapter is opt-in and qualified on the Windows egui sample only.

## Update procedure

| Step | Success | Unsupported or failure |
| --- | --- | --- |
| Runtime presentation data | Host validates and redraws in the same process | Invalid values retain the last valid document and host diagnostics. Rust source is not automatically converted to settings. |
| Eligible code patch, when enabled | Compile a patch; require a newer captured frame with a higher patch count and the same app PID | Invalid Rust: keep the session and wait for the next save. Valid but ineligible: rebuild and restart, then start a new patch session. Compiler error, supervisor exit, app exit or acknowledgement timeout: disable patching for this run and move to a normal build. (Compiler errors: superseded 27 December 2026, see the fourth update.) |
| Normal targeted build | Stage a new executable before closing the old app | Keep a responsive old app. Show the error and wait for a corrected save; repeating a known invalid build would not help. |
| Restart with host restoration | Require an owned session and an app observation/frame before accepting startup | Unsaved presentation previews defer replacement. An unresponsive app is left for inspection rather than killed or taken over. |
| Sample cold start | If sample startup exits, back up state and retry once without optional restoration | Custom hosts are not assumed to support cold starts or a particular state format. |
| Last verified executable | If a new executable cannot start, attempt the last verified on-disk version | Try each recovery once. If recovery exits, wait for a corrected save instead of looping. In-memory-only patches are not preserved in the backup executable. |

An initial build failure also leaves the runner watching, so fixing and saving source can recover without restarting the tool. Decisions are printed and appended to the private run directory's `updates.jsonl`; compilation and host diagnostics are in `build.log`, `hotpatch.log` and `app.log`. Runtime-data validation remains the host runtime's responsibility.

## Controlling the patcher

DX normally watches source and applies patches independently. A second watcher checking those same files cannot reliably intercept an incompatible edit before DX sees it.

The managed adapter therefore builds a private compiler snapshot of the known sample workspace. Users and LLMs still edit the real source. The runner captures build inputs, checks eligible changes, and copies only accepted edits to that snapshot. It is generated build input, not a component-authoring stage or a second source of truth.

The parser compares declarations with function and method bodies removed. Existing Rust files within the egui binary's source may qualify. Added/deleted files, type definitions, signatures, imports, local item declarations, build configuration, external assets and library-crate changes use rebuild/restart. Invalid or incomplete Rust waits for the next save. A patch requires a live captured-frame acknowledgement, not just a compiler log claiming success.

The runner owns the patch supervisor and compiler descendants. Before starting a fallback Cargo build, it stops the compilers while preserving the identified preview app and its descendants. While that app runs, the supervisor (dx) stays, idle; see the second update below. Shutdown is bounded; failure to stop an owned compiler refuses a competing build. Attached processes are tracked by PID and start time. Session ownership is checked before app closure or removal of a dead app's stale manifest.

## Boundaries

- `--experimental-hotpatch` enables the adapter. Default execution and `--restart-only` use the native rebuild path.
- Update, 6 December 2026: the adapter also covers the `egui-library` sample, whose UI is in a library crate, and bodies inside a `rust_ui_live_hot::boundaries!` block count as function bodies. See the [record](../validation/2026-12-06-library-boundaries.md).
- (Superseded 26 December 2026 for other Windows egui apps, see the third update.) The adapter currently targets the Windows egui sample and the measured dx 0.7 CLI. It does not provide universal application/library support. Missing tools and unsupported host/platform combinations fall through automatically.
- DX 0.7 splits app arguments on whitespace. The adapter declines paths/arguments requiring quoting and uses native rebuild instead. It uses locked offline builds and one Cargo build process at a time, with eight jobs.
- The syntax gate catches declared structural changes; it is not an ABI or memory-safety proof. Macro expansion, retained closure/local state and the Windows stack-probe issue still require backend qualification. The opt-in flag remains necessary.
- A failed patch disables that backend for the remainder of the run. A fresh run can try it again. This prevents repeatedly retrying a failed backend on every save. See the update below for what no longer counts as a failure.
- General application state still belongs to the host. Sample cold starts preserve the preceding state file in `state-before-cold-*.json` before new telemetry can replace it. No real application documents are migrated or reset.

## Update, 21 December 2026: a rejected edit is not a failed backend

The first version disabled patching for the run after any edit it could not patch, including a half-finished save. The cases are now separate.

| Case | Action | `updates.jsonl` |
| --- | --- | --- |
| A changed file is not valid Rust | Compile nothing. Keep the app and the patch session. Compare the next save with the source the app is running. | `hotpatch: waiting`, with file, line and column |
| Only comments or spacing changed in the sample's own source | Compile nothing. Keep the app and the patch session. dx starts no build for such an edit, so waiting for a patch would time out. Doc comments count as code. | `hotpatch: unchanged` |
| Valid, but not patchable (types, signatures, imports, files, configuration) | End the patch compiler's builds, then run a normal build. If it succeeds, close the app under the usual unsaved-preview rule and start a new patch session, which launches the app. | `hotpatch: paused`, later `ready` |
| Backend failure (compiler, timeout, supervisor or app exit) | Disable patching for the run, then rebuild and restart. (Compiler errors: superseded 27 December 2026, see the fourth update.) | `hotpatch: fallback` |

- The order in the second case keeps one Cargo build at a time, and keeps the old app open if the build fails. The cost is a second build by dx, with no window open while it runs. If the new session cannot start, the runner uses the executable it has just built.
- (Superseded 27 December 2026, see the fourth update.) Only syntax counts as invalid. A type error in a function body is found by the patch compiler, so it is still a backend failure and disables patching for the run.
- A `.rs` file outside the sample's own source that never parsed (a fixture or template) does not make the runner wait.
- A new session removes the previous `compiler-snapshot` and `boundaries.json`, so a run directory can be reused. This happens only while the runner holds the directory's lock. A symlink or junction named `compiler-snapshot` is refused and its target is not touched.
- The patch log also carries the app's output. Only dx's own failure messages, directly after its time and level prefix, count as a failed patch.
- An acknowledged patch is reported with its changed pixel count and bounds, compared with a frame captured just before the patch. Zero changed pixels is stated and is not a failure, because a logic-only edit is valid. The comparison cannot tell a patch from other changes in that time, such as typing or animation.

See the [record](../validation/2026-12-21-first-run-fixes.md).

## Second update, 21 December 2026: dx stays until its app has closed

dx holds the other end of the app's stdout and stderr. Stopping dx made the next `println!` in the app panic, so an unsaved preview was lost. This affected a paused session, a backend failure and stopping the runner.

**Decision:** the runner ends dx's builds but keeps dx itself, idle, until the app has closed.

- **One Cargo build at a time.** dx builds only when its private snapshot changes, and only the runner changes that. Before Cargo starts, the runner stops every compiler process under dx. It then requires that dx has logged the end of its last build and has had no compiler for 300 ms. Without that log message, it requires 3 seconds with no compiler. If this takes more than 10 seconds, it stops dx as before and records `hotpatch: stopped`.
- **Ownership is unchanged.** Only processes below the runner's own dx are stopped, never the identified app or its children. An idle session never patches again. A new session starts only after the old dx has stopped.
- **Stopping the runner.** If the app from a patch session has an unsaved preview, the runner records `stop: waiting` and stays until the preview is saved or reverted. It then closes the app and exits. The runner consumes the `stop` file, so a second Ctrl+C or a new `stop` file exits at once, and an app that prints may then exit too. If the app fails to answer or close 10 times in a row, the runner records `stop: gave-up` and exits. An app started by the rebuild path writes to `app.log`, so it is still left running, as before.
- **Ctrl+C.** dx now runs in its own process group on Windows, like a natively launched app. Before, Ctrl+C in the runner's terminal also reached dx and the app.

**Alternative rejected:** give the app output handles that outlive dx. dx always creates the pipes and has no option to change them. The app would have to replace its own handles, which needs `unsafe` code or a new dependency, and a change in every host.

The cost is one idle dx process while a restart is deferred or a build is broken. Killing the runner itself still leaves dx running, as before.

See the [record](../validation/2026-12-21-app-output.md).

## Third update, 26 December 2026: any configured app

The adapter had a fixed list of two sample packages and copied only this repository's folders. Now `--patch-root` names the source directories whose bodies may be patched and `--patch-features` adds Cargo features to patch builds. The samples use the same path with preset values.

- **Explicit, not guessed.** Without `--patch-root`, a custom app is rebuilt and restarted, as before. The runner cannot tell which code runs under a boundary.
- **The snapshot is the whole Cargo workspace**, as `cargo metadata` reports it, without build output, tools, version control and the run directory. A build may read any file, so a shorter list would fail in ways that are hard to explain. Copied files keep their times on Windows, so a new session compiles only what changed.
- **Refused with a reason:** a patch root outside the workspace, a relative path dependency that leaves the workspace, and a link inside it. These use rebuild and restart.
- **Compile time does not count against a limit.** The start limit was 90 seconds and the patch limit 15 seconds, whatever dx was doing. A real app's first build takes minutes, and one patch can compile for more than 10 seconds. Both limits now count only time without Cargo or rustc running under dx. An app that never opens its session still reaches the limit.
- **Items inside functions.** An edit was refused if its file had any item declared inside a function. That is common in real code. Now only a change to such an item is refused.

The cost: a compiler that hangs is not timed out. Stop the runner in that case. See the [record](../validation/2026-12-26-configured-apps.md).

## Fourth update, 27 December 2026: a type error pauses patching, and a normal close ends the run

**A patch that does not compile.** The patch compiler finds errors that the syntax check cannot, such as a type error. Until now that disabled patching for the run, although the code was usually at fault. Now the runner pauses patching and lets Cargo decide. One Windows x64 session on 27 December 2026 (`egui-library` sample, unmodified dx 0.7.11) checked this: a patch, a type error, the corrected save, a patch in the new session, then a normal window close that ended the run with exit code 0. Both patches changed captured pixels in the same process. A panic under dx, a close during a patch and Ctrl+C during a patch were not tried.

| Case | Action |
| --- | --- |
| The patch does not compile, and Cargo fails too | The code was at fault. Keep the app open and show Cargo's errors. Patching resumes after the next successful build and restart. |
| The patch does not compile, but Cargo succeeds | The patch backend was at fault. Restart with Cargo's build and disable patching for the run. |
| Acknowledgement timeout, supervisor exit or app exit | Disable patching for the run, as before. |

The cost: after a type error, the corrected save is a rebuild and restart, not a patch.

**Closing the window.** The runner treated every exit of the app as a crash, so it rebuilt and reopened an app that the user had closed. A success exit status together with a removed session manifest now counts as a normal close and ends the run, recorded as `app: closed`. When dx launched the app, only dx has the exit status, so the runner looks for dx's own `exited gracefully` line in `hotpatch.log`. Without that line the exit is a crash. This also applies while a build runs or a restart is deferred. Any other exit is recovered as before.

**Stopping during a patch.** This is recorded as `stop: requested`, not as a failed patch, and starts no rebuild.

**`const fn` bodies.** An edit to the body of a `const fn` now needs a rebuild and restart. Such a function can decide a type's layout, for example through an array length, and the syntax check compared only declarations.

**Options and run directories.** `--patch-root` and `--patch-features` are refused without `--experimental-hotpatch`, unless `--restart-only` is given, because they would have no effect. Reusing a run directory also removes the preview executables that the earlier run copied there.

See [validation](../validation/2026-12-03-ordered-fallbacks.md) and [the live workflow](../LIVE-WORKFLOW.md).
