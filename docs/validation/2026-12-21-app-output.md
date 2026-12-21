# An app that prints survives the end of its patch session

21 December 2026. Windows 11 x64, dx (dioxus-cli) 0.7.11. Policy: [decision 0004](../decisions/0004-ordered-live-update-fallbacks.md).

## Cause

dx starts the app with piped stdout and stderr and holds the other ends. When the runner stopped dx, the app's next `println!` or `eprintln!` panicked.

## Real runs

Each run used `--sample egui-library --experimental-hotpatch`. Unless stated, the app was patched to print to both streams on every frame, then given an unsaved presentation preview. "Before" is the runner at `75a8034`. The sample edits were temporary and have been restored.

| Case | Before | After |
| --- | --- | --- |
| Signature change that does not compile | App gone about 0.5 s after the failed build; preview lost | Same PID, preview still unsaved, output still logged |
| Then corrected, then the preview reverted | Not reachable | Restart deferred until the revert, then a new session with a new dx; the next edit patched |
| Type error in a body (backend failure) | App gone; preview lost | Same PID and preview; restart after the revert; dx then stopped |
| Runner stopped with the `stop` file | App gone; preview lost | Runner waits; after the revert it closes the app and exits with 0 |
| Ctrl+C in the runner's console, app that does not print | App gone; preview lost | Runner waits; app and preview kept |
| Ctrl+C, then Ctrl+C again | Not run | The first waits. The second exits at once, and the printing app is lost, as the runner's message says |
| `stop` file, then a new `stop` file | Not run | The first is consumed and waits. The second exits at once |
| Patch timeout of 100 ms, dx still compiling, app not printing | Not run | dx's build ended, app and preview kept, restart after the revert |
| Comment-only edit, for which dx starts no build | Not run | Fallback after the 15 s timeout; app and preview kept |

No dx, compiler or app process was left after any run.

One Cargo build at a time: in the signature, type error, comment and timeout cases, process trees were sampled throughout. The runner's Cargo was running in 23 samples, and dx had no compiler process in any of them. Sampling cannot exclude a shorter overlap.

## Checks

Tests and Clippy with warnings denied for `rust-ui-live`, a format check, and the `dev_smoke` lifecycle check.

## Not verified

- macOS and Linux. The adapter is qualified on Windows only.
- An app that never answers while the runner stops. The limit of 10 attempts is covered by a unit test only.
- A dx that does not become idle within 10 seconds. The runner then stops it, as before, and says that the app may exit.
- A full rebuild that dx starts by itself after a rejected patch. Its messages were read from the dx 0.7.11 source and are covered by a unit test only.

## Found here and fixed next

A comment-only edit in the sample's source counted as patchable, but dx builds nothing for it. The runner waited for the 15 second timeout and then disabled patching for the run. It now records `hotpatch: unchanged` and keeps the session. In a real run the comment save was answered in 0.5 s, and the next code edit was patched in the same process with the unsaved preview kept.
