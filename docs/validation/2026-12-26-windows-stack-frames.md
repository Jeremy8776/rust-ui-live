# Large stack frames hot-patch on Windows with a one-line dx fix

26 December 2026. Windows 11 x64, rustc 1.98.1, dx (dioxus-cli) 0.7.11, `subsecond` 0.7.10. Source: `d823c19`. This closes the cause of limit 1 in [decision 0002](../decisions/0002-code-hotpatch-and-frame-verification.md), but only for a locally built dx.

## Cause

Known upstream: [DioxusLabs/dioxus#5966](https://github.com/DioxusLabs/dioxus/issues/5966). A patch reaches functions in the original executable through small jump stubs. On Windows x64 dx wrote those stubs as `mov rax, address; jmp rax`. A function with a frame over 4 KiB calls `__chkstk` with the frame size in `RAX`. The stub replaced that size with an address, so `__chkstk` probed far past the end of the stack.

The fix in [DioxusLabs/dioxus#5967](https://github.com/DioxusLabs/dioxus/pull/5967) jumps with `jmp [rip+0]`, which changes no register. On 26 December 2026 that pull request was open, and dx 0.7.12 still had the old stub.

## Runs

Each run used `--sample egui-library --experimental-hotpatch` and body-only edits in `examples/egui-library/ui/src/live.rs`. A large frame is a local byte array that is kept with `black_box` and summed into visible text. The only code difference between the two dx builds is the stub. The sample edits were temporary and have been restored.

| Edit, in order | dx 0.7.11 | dx 0.7.11 with the fix | Changed pixels with the fix |
| --- | --- | --- | --- |
| Marker text (control) | patched | patched | 26 |
| 16 KiB array in `live::page` | app exited: `thread 'main' has overflowed its stack`, `0xc000041d` | patched | 320 |
| Same array, new text | not reached | patched | 344 |
| 256 KiB array in `live::page` | not reached | patched | 337 |
| 8 KiB array in `live::card` | not reached | patched | 23,798 |
| Original source | not reached | patched | 23,496 |

- With the fix, all six patches ran in one process. Save to acknowledged patch took 2.3 to 2.8 s.
- Both columns were run twice: with the workspace's `opt-level = 1` for the sample packages, and with `opt-level = 0`. The outcomes and pixel counts were the same.

## Build the fixed dx

Until a dx release contains the fix, build it from the released source and keep it beside the normal one:

1. Copy the `dioxus-cli-0.7.11` source from Cargo's registry cache to `.local/dx-0.7.11-stackfix`.
2. In that folder, apply the pull request's diff with `patch -p3`. It changes only `src/build/patch.rs`.
3. Add an empty `[workspace]` table to the end of its `Cargo.toml`, so that Cargo does not treat it as part of this workspace.
4. Build it, then select it with `--dx`:

```sh
cargo install --path .local/dx-0.7.11-stackfix --root .local/tools-stackfix --locked -j 8 --features disable-telemetry,no-downloads
./target/debug/rust-ui-live dev --sample egui-library --experimental-hotpatch --dx .local/tools-stackfix/bin/dx.exe
```

The build took 5 minutes 27 seconds. Both builds report version 0.7.11, so check the path, not the version.

## Not verified

- The `egui` sample and any real application, including the launcher.
- 32-bit Windows, which has a similar stub that the pull request does not change.
- Windows on Arm, macOS and Linux.
- Whether `opt-level = 1` can be removed. It stays, because the released dx still needs it.
- Other patch limits, such as changed type layouts and `thread_local!`, are unaffected.
