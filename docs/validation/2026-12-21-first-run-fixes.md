# First-run fixes in the development runner

21 December 2026. Windows 11 x64, rustc 1.98.1, dx (dioxus-cli) 0.7.11. Policy: [decision 0004](../decisions/0004-ordered-live-update-fallbacks.md).

## Faults reproduced first

Each was run against the unmodified runner (`d98425f`) with `--sample egui-library --experimental-hotpatch`.

| Fault | What happened |
| --- | --- |
| Second run in the same run directory | `Compiler snapshot already exists; use a fresh run directory`, then rebuilds only |
| Half-finished save | `hotpatch: fallback`; the corrected save was a rebuild, not a patch |
| App printing `error: app stderr` | The next good patch was reported as `Patch compilation failed` |

## Real runs after the fix

All runs used the default run directory, with the snapshot from the earlier run still in it. Pixel counts are from captured frames of 403,200 pixels (720 x 560). The sample edits were temporary and have been restored.

| Edit | Result | Changed pixels | Bounds (x, y, w, h) |
| --- | --- | --- | --- |
| Marker text in `live::page` | patched | 26 | 61, 34, 5, 6 |
| Unclosed string | waiting; same process and session | not compiled | |
| The same line corrected | patched, same process | 18 | 61, 34, 5, 6 |
| Text in `footer_body` (private on purpose) | patched, stated as no change | 0 | none |
| Counter step, logic only | patched, stated as no change | 0 | none |
| Parameter added to `live::card` | paused, rebuilt, new patch session; 8.7 s in total with warm caches | new process | |
| Marker text after that restart | patched | 51 | 61, 34, 10, 6 |
| Struct field with an unknown type | paused; build failed; old process kept | | |
| Field removed again | rebuilt, new patch session | new process | |
| Signature change with an unsaved preview | restart deferred, app kept; resumed after revert | new process | |
| Marker text while the app prints `error: ` | patched | 25 | 61, 34, 5, 6 |
| Unknown name in a body (type error) | fallback; disabled for the run, as intended | | |
| App process killed | fallback; rebuilt and restarted without patching | | |
| App killed while the source was invalid, then the source put back | last good app shown, then rebuilt and restarted | | |

## Checks

One Cargo process at a time, `-j 8`:

- Tests for `rust-ui-live`, and for `rust-ui-live-hot`, `rust-ui-live-demo` and `rust-ui-live-library-demo` with `hotpatch`.
- Clippy with warnings denied for the same packages and features, and a format check for `rust-ui-live`.
- The `dev_smoke` lifecycle check, which now also requires the compiler error in the terminal output.
- `cargo check` with Rust 1.95.0 for the packages and features in the new CI job.

The first run of the new `hotpatch` lint step found a dead-code warning in the `rust-ui-live-hot` tests, now fixed.

`dev_smoke` could not resolve its fixture at first, because `serde` 1.0.229 has been yanked and the fixture had no lock file. The fixture now starts from the checkout's `Cargo.lock`.

## Not verified

- The changed CI workflow has not run on GitHub. Its commands were run locally.
- macOS and Linux were not run. The symlink test there is compiled only on Unix.
- A dx failure other than a compile error. The `Failed to hot-patch app` and `Failed to open app` messages were read from the dx 0.7.11 source, not produced.

## Found and left open

- An app that prints to stdout or stderr exits within about half a second when its patch compiler is stopped, because dx holds the pipes. The unmodified runner does the same. An unsaved preview in such an app is lost. Fixed later the same day: see [the record](2026-12-21-app-output.md).
- `serde` is pinned to the yanked 1.0.229. A project that adds these crates without a lock file that already has that version cannot resolve them.
- Starting the first patch session has a fixed 90 second limit. A cold build took 31 seconds here; a slower machine or larger app could exceed it.
