# Portable Rust runner and launcher trial

3 December 2026. Extends the [first-version record](2026-12-03-v01.md).

## Implementation

The `dev` command is implemented in Rust. It invokes Cargo and the preview executable directly, watches local source files, parses Cargo's executable artifact, and stages a separate running copy. No Python or PowerShell helper is required. Ctrl+C is handled with the MIT/Apache-2.0 `ctrlc` crate; child previews have a separate process group so a terminal interrupt cannot bypass dirty-preview protection.

Only a successful build can replace a process. Inspection and Close use the host's authenticated editing endpoint. Dirty previews defer replacement; stopping a runner with dirty presentation values leaves that preview running. The host owns its state-file format and restoration. The sample mode supplies the existing sample options; generic hosts receive explicit argument/path placeholders.

## Windows checks

- CLI formatting, targeted test and Clippy with warnings denied passed.
- The standalone Rust `dev_smoke` executable passed eight lifecycle checks with a CPU-only host: launch, dirty deferral, revert/restart, host restoration, failed-build retention, successful recovery, same-process data saves and normal shutdown/manifest/lock cleanup.
- The fixture restores an explicitly seeded name and counter. This is a stand-in for arbitrary host documents, not evidence that the runner can restore an unknown application's state.
- One Cargo process ran at a time, with eight jobs. No workspace build or local CI was run.

## macOS and Linux checks

CI now has native `macos-latest` and `ubuntu-latest` jobs for core/CLI tests, CLI lint and the same Rust runner lifecycle check. The Windows job also runs it. Results belong to the workflow run for the reviewed commit; adding jobs alone is not recorded as a pass.

These CPU-only checks do not qualify native egui/Iced windows, focus, platform packaging, Wayland or browser/Wasm behaviour. The sample/native GUI checks in this session ran on Windows.

## Launcher P0-1

Source: [PR #1804](https://github.com/storytold/craft-launcher/pull/1804), `d837f1276bf324db993cb1314829b598dbd28f2a`.

Compiled and ran the actual UI crate, hosted by the [preview wrapper](../../integrations/craft-launcher/README.md). The native Rust trial executable verified viewport resizing, existing theme/text/view/density mapping, temporary preview, undo, four file saves preserving PID and pinned state, explicit save, invalid-file retention, Appearance at 560 px, and normal session cleanup. Four save-to-polled-app/viewport samples were 110, 108, 107 and 108 ms.

The in-memory backend discards all commands. Native feature-flag loading, MCP configuration, installs and updates were not tested by this wrapper. This is not approval of every behaviour in the PR.

## Launcher P0-2

Source: [PR #1807](https://github.com/storytold/craft-launcher/pull/1807), `a49af65af8a09af4f5f51783237c14808c77e731`.

The same final Rust wrapper and native trial passed against this UI crate. Four save-to-polled-app/viewport samples were 46, 108, 108 and 106 ms. An earlier native run additionally checked stale/out-of-range edits, dirty Close refusal and external-change conflict/revert.

Both builds retained the launcher's pinned egui/winit forks. Its supported offline catalogue override used a signed catalogue and 22 SHA-256-verified icons from an existing cache, after the initial network-dependent build could not resolve the catalogue host. No application source, dependency pin, installed launcher or user settings were changed.

## Limits

- The PRs conflict in `app.rs`, `settings_dialog.rs`, `views.rs` and `tests/ui.rs`. Their merged combination remains untested. Separate clean linked worktrees preserved active work.
- Observations identify a UI layout pass and OS-reported viewport width, not a screenshot or physical display latency. Text-scale/theme/view/density checks verify host settings consumed by the UI, not independent pixel measurements.
- The wrapper retains a UI instance during presentation changes. It does not restore that launcher's UI state across a source rebuild.
- The wrapper is an explicit integration with six properties. Arbitrary Rust constants and structural source changes still require compilation.
- The existing unsigned Windows ZIP is an earlier development bundle. It does not contain the new `dev` command; rebuild the CLI from current source. No cross-platform release bundle is claimed.
