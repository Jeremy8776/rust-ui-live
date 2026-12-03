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
- The operator reported split-screen bounds being lost on restart. An explicit before/after geometry check reproduced it. Removing the trial launch override did not solve it: the shared host also fits the restored window to its monitor. That native integration fix is pending.
- A separate headless workspace-library probe executed a changed library function in the same PID (445 ms backend patch time). A second probe with a hyphenated package name also patched in place (414 ms). These are compiler probes, not proof of launcher hot reload.

## Remaining limits

The native host explicitly reports source rebuild support, with code patching and runtime presentation properties disabled. Source changes still compile and restart. An arbitrary prebuilt executable cannot be attached automatically. The helper embeds development source/tool locations and must be rebuilt if moved. Saved settings use an isolated profile; transient searches, drawers and scroll position are not qualified. Window-bound restoration is currently a reproduced integration defect. Actual launcher hot reload remains unimplemented and unqualified; automatic rebuild/restart is only the fallback. A separate stage is optional, and was not needed for the confirmed source-edit trial. No upstream launcher PR or release was created.
