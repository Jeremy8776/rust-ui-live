# Native launcher startup trial, 3 December 2026

## Scope

Windows local trial of `storytold/craft-launcher` issue 1803 against launcher main `b66948621694f54593a35aeb134269eb07d6d070` (0.20.7). An independent development checkout preserved the operator's existing app and worktrees. The operator observed and interacted with the window; no computer-control automation was used.

## Failures found

1. The first trial used an isolated wrapper. Its backend discarded commands, leaving every card at `Checking…`; its shell also differed from the normal app. Acknowledging that wrapper's session did not establish a correct baseline. The operator rejected it. It was stopped and replaced with the actual native shell and backend.
2. Windows canonical paths use the verbatim prefix. Appending a forward-slash suffix to a substituted path, such as `{run}/live.json`, produced OS error 123. A regression test reproduced the failed file read before the fix. Expansion now normalises only path suffixes, preserving unrelated arguments and native Unicode paths.
3. The runner had no way to preserve an explicitly enabled development feature. `dev --features` now forwards the feature list to Cargo rebuilds and eligible patch builds. The lifecycle fixture fails compilation unless its selected feature remains enabled.
4. An existing executable does not identify its source checkout or implement session registration automatically. The opt-in [native recipe](../../integrations/craft-launcher/NATIVE.md) connects the normal development entry point to the watcher and keeps the real UI and backend. The previously installed test executable was not overwritten.

## Observed native behaviour

- Opening the instrumented desktop executable with no arguments started the watcher, built the same desktop package with `live-ui`, and opened the native app. The app registered a live session and reported real native UI passes. The operator confirmed this was the expected launcher UI.
- A source save changed the view dropdown into a single-click Small → Medium → Large → table/list cycle. The watcher rebuilt the real app and obtained a new process acknowledgement. Cargo reported 15.49 seconds for this incremental source build; this is not a physical-display latency measurement.
- The operator confirmed the single-click cycle worked. The wide-header control uses existing translated labels, theme colours, button semantics and a visible focus indicator, with a per-frame guard against advancing twice during repeated egui passes. The UI behaviour change remains local to the launcher trial and is not part of this repository's PR.

## Validation

- CLI: four unit tests passed, including the reproduced Windows path regression.
- CLI: all-target Clippy with warnings denied passed; formatting passed.
- Rust lifecycle smoke: all twelve scenarios passed with an explicitly required feature enabled, including initial failure, startup recovery, failed-build retention, host-restored state and shutdown.
- Native launcher: build passed with `live-ui`; 57 unit tests plus three integration tests passed; all-target Clippy with warnings denied and workspace formatting check passed.
- Launcher UI crate: all-target Clippy with warnings denied passed; 189 unit tests passed. The UI integration run initially passed 172 checks and failed one accessible-name lookup introduced by the local edit. Keeping the name `View` and exposing the current mode separately fixed it; all 173 UI integration checks then passed.
- The real native app retained the same reachable process after an intentional compile failure. Correcting the source automatically started a new process and restored the observed saved view and icon size.
- The operator reported split-screen bounds being lost on restart. An explicit before/after geometry check reproduced it. Removing the trial launch override did not solve it: the shared host also fits the restored window to its monitor. Keeping native hit testing while skipping the first-frame monitor fit restored all four recorded bounds exactly on reopening. This was measured on the local Windows display setup.
- A separate headless workspace-library probe executed a changed library function in the same PID (445 ms backend patch time). A second probe with a hyphenated package name also patched in place (414 ms). These are compiler probes, not proof of launcher hot reload.

## Experimental same-window hot reload

The actual desktop launcher applied two source saves in the same process with unchanged outer window bounds. The first changed the view button's corner radius and border. The operator confirmed the visible change and that the window stayed in place. The second restored the original style. Save to application acknowledgement took 9.41 and 7.42 seconds. The acknowledgement required the edited Rust code to execute and the patch count to advance. This is application telemetry with operator confirmation of the first edit.

The working boundary was the button's small drawing function in `artcraft-launcher-ui-egui`, dispatched through a Subsecond function pointer. Drawing the complete launcher through that boundary initially opened, then the first delivered patch exited with Windows status `0xc000041d`. The exception's underlying cause was not determined. Restricting the boundary to one drawing function allowed both edits to run in place.

Four conditions mattered for this local Windows DX 0.7.11 build:

- DX and the launcher both compiled Windows resources. The opt-in patch build used DX's resources to avoid duplicate icons.
- DX's fat linker looks for dependency archives inside its compiler workspace. An external Cargo target directory produced a zero-byte archive. A target directory inside the checkout fixed the link.
- The fat executable retained imports for Common Controls v6 functions such as `TaskDialogIndirect`. A Windows Common Controls v6 manifest fixed the startup failure (`0xc0000139`).
- DX attempted to replay the web app when the shared UI library changed. The web app was excluded from the desktop compiler workspace for the trial, resolving the missing replay arguments.

The initial cold build in the new cache took 346.58 seconds before the Windows manifest fix. A subsequent warm desktop build with the smaller boundary took 24.51 seconds. Both patch saves compiled Rust. This experiment used DX directly. The native executable's normal bootstrap still uses the managed rebuild/restart path, and that path remains the recovery mechanism to connect to this adapter.

## Remaining limits

The normal native entry point uses rebuild and restart. The local experimental launcher hot reloaded one drawing function. Wider changes, the transition from the patcher to automatic restart, snap group membership, and other monitor setups remain unverified. An arbitrary prebuilt executable cannot be attached automatically. The helper embeds development source and tool locations and must be rebuilt if moved. Saved settings use an isolated profile. Transient searches, drawers and scroll position across a process restart remain unverified. No upstream launcher PR or release was created.
