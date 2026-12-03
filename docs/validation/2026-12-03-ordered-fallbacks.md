# Ordered fallback validation

3 December 2026. Windows x64, Rust/Cargo 1.98.1, dx 0.7.11; eframe/egui 0.36.2. Targeted local checks only, one Cargo build process at a time and eight jobs. Native records are stored under ignored `.local/ordered-*` run directories; credentials and runtime manifests are excluded from this record.

## Automated checks

- Three CLI tests passed: declaration/signature compatibility versus drawing-body edits; library/add/remove rejection; source saves and ignored runtime/worktree paths.
- Two egui tests passed, covering the real card and preservation of sample state through presentation updates/invalid saves.
- Warnings-denied CLI Clippy passed for all targets.
- The extended Rust `dev_smoke` check passed 12 lifecycle assertions: unsupported adapter fallback, initial compile failure and corrected-save recovery, failed startup and last-verified restoration without a retry loop, subsequent corrected-save recovery, launch, dirty deferral, revert/restart, host-owned state restoration, failed-build retention, same-process data saves and clean session/lock removal.

## Native GUI cases

| Case | Observed result |
| --- | --- |
| Eligible function-body edit | A newer frame with a higher patch count was captured in the same app PID. |
| New struct declaration | Rejected before syncing to the compiler snapshot. Normal build/restart produced a new app PID. The struct was absent from the patcher's source snapshot. |
| Invalid Rust after restart | Normal build failed and the prior process remained responsive. A corrected source save rebuilt and recovered. |
| Eligible but uncompilable method call | Patch compilation failed, then normal compilation failed. The original process remained responsive. Corrected source recovered through normal rebuild/restart. |
| Forced 100 ms patch acknowledgement deadline | The patch compiler tree stopped, then a native build/restart succeeded. No competing compiler remained at the end of the test. |
| Missing dx executable | Native build/restart was selected automatically. |
| Corrupt sample restore file | Stateful startup exited; cold start succeeded and the preceding restore bytes were retained in a separate backup. |

The main GUI trial used run `ordered-native-1796323468896529900`; error trials used `ordered-compile-failure-1796323693307513000`, `ordered-timeout-1796323710467805000` and `ordered-missing-tool-1796323723688565500`. Each completed successfully, closed its owned app and stopped its runner. Temporary edits to real sample source were restored exactly after each trial.

These checks validate the update/recovery procedure on this host, not arbitrary patch memory safety. Captured-frame acknowledgement identifies code-patch delivery and a new rendered frame, not physical-display latency. The preceding cleanup record has two independently pixel-diffed source-edit observations; this trial did not repeat latency benchmarking.

## Limits

- The managed patch adapter remains opt-in and limited to the Windows egui sample. Other platforms, toolkit code-patch adapters, real suite-wide adoption and app-library patching remain unqualified.
- The parser gate catches declared structural changes. It does not resolve the Windows stack-probe issue, macro-expanded ABI changes or every form of retained local/closure state.
- Sample cold-start behaviour is explicit. Custom hosts keep their own restoration contracts and are not reset by an assumed sample API.
- The last verified on-disk executable can predate in-memory patches. After failure, a source correction and rebuild is required to catch back up.
- Live Windows/macOS/Linux CI results are not claimed by this local record. Existing CI runs the targeted tests, lint and portable lifecycle check.

[Procedure and architecture](../decisions/0004-ordered-live-update-fallbacks.md).
