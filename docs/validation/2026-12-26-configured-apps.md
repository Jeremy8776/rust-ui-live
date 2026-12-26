# Hot-patching a configured app, not only the samples

26 December 2026. Windows 11 x64, rustc 1.98.1, dx (dioxus-cli) 0.7.11 with the [stack-frame fix](2026-12-26-windows-stack-frames.md), `subsecond` 0.7.10. Design: the third update in [decision 0004](../decisions/0004-ordered-live-update-fallbacks.md).

## Subject

A private clone of the ArtCraft launcher (`6ad801ee`), with its UI in the library crate `crates/ui-egui`. Fifteen lines were added to the clone's mock mode so that it opens the session it is given, honours Close and captures frames. The launcher ran only with `--mock-state`: an in-memory backend, no real installs, settings or login entry. The launcher's own repository was not changed.

```sh
rust-ui-live dev --manifest-path CLONE/Cargo.toml --package artcraft-launcher \
  --features live-ui-hotpatch --experimental-hotpatch --patch-root CLONE/crates/ui-egui/src \
  -- --mock-state CLONE/docs/mock-state.json --ui-live-session {session}
```

## Launcher results

Edits in order, all in `crates/ui-egui/src/views.rs`, with the default 15 second patch limit:

| Edit | Outcome | Changed pixels of 1,296,000 | Save to outcome |
| --- | --- | --- | --- |
| Start, dependencies already built | ready | | 56.9 s |
| Heading added in `grid` | patched, same process | 419,563 | 17.9 s |
| 16 KiB array in `grid` | patched, same process | 881 | 19.6 s |
| Half-finished line | waited, nothing compiled | | 0.9 s |
| The same line finished | patched, same process | 843 | 17.8 s |
| A private method's signature | rebuilt, restarted, patching resumed | | 101.5 s |
| Heading after the restart | patched, same process | 419,563 | 18.9 s |

- An earlier run on the same clone had the same outcomes with a 120 second limit, in 14.4 to 21.4 s per patch. Its first start, with nothing built, took 340 s. A captured frame from that run was opened and shows the added heading.
- Pixel counts differ between runs because the edited text and the window's state differ. They show that the patch was drawn, not that it is correct.
- dx prints a much shorter time (2.5 to 3.0 s) than the time from save to acknowledged patch. Use the longer one.
- In the restart, the normal Cargo build took 64 s, and then dx built again.
- The snapshot was 12 MB.

## Samples and lifecycle

- `egui-library` with the same runner: all six edits from the stack-frame record patched in one process, with the same pixel counts (26, 320, 344, 337, 23,798 and 23,496), in 2.4 to 2.8 s.
- `dev_smoke` passed. `cargo clippy` for the CLI had no warnings and its 30 tests passed.

## The plain `egui` sample, and a second start

Edits in `examples/egui-preview/src`, with `--sample egui --experimental-hotpatch` and the fixed dx. The sample edits were temporary and have been restored.

| Edit, in order | Outcome | Changed pixels of 705,600 | Save to outcome |
| --- | --- | --- | --- |
| Marker text in `Preview::show` | patched, same process | 71 | 6.2 s |
| 16 KiB array in `Preview::show` | patched, same process | 694 | 5.7 s |
| Text in `cards::setting_card` | patched, same process | 2,295 | 5.2 s |
| Half-finished line | waited, nothing compiled | | 0.6 s |
| The same line finished | patched, same process | 21,906 | 5.2 s |
| New function | rebuilt, restarted, patching resumed | | 24.1 s |
| Text after the restart | patched, same process | 1,728 | 5.6 s |
| Original `Preview::show` | patched, same process | 723 | 5.6 s |

The first run of this table found a fault. Patching did not resume after the restart, and it was then off for the run.

- **Cause.** dx caches the workspace's own libraries in `libdeps-<hash>.a`. A snapshot build has none below its own workspace, so dx writes an empty file. A later session with unchanged libraries has the same hash, uses the empty file, and the linker stops with `unknown file type`.
- **Effect.** It also stopped an ordinary second start. Without edits, both samples failed when started again. It did not show in the earlier runs because each had changed a library.
- **Why now.** The previous runner rewrote every source file in the snapshot, so libraries were always rebuilt. The new snapshot keeps file times.
- **Fix.** The runner removes empty `libdeps-*.a` files from the target directory before it starts dx. After the fix, each sample was started twice without edits and all four starts were ready, in 6.3 to 8.5 s.

## Changed because of this work

- Compile time no longer counts against the start and patch limits. The launcher needs longer than the old 15 seconds for one patch.
- An app that never opens its session does not count as a build, so it still reaches the start limit. This is covered by unit tests, not by a run.
- An item declared inside a function blocks a patch only when that item changes. `views.rs` has such items.

## Limits

- One real application, in mock mode, on one machine.
- Windows only. The host must connect to dx, open its session and capture frames.
- App arguments with spaces or quotes, links in the workspace, and relative path dependencies outside it use rebuild and restart.
- A compiler that hangs is not timed out.
- dx 0.7.11 and 0.7.12 without the fix can still crash the app on a function with a frame over 4 KiB.
