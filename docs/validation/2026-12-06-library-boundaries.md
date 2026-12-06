# Hot-patching UI code in a library crate

6 December 2026. Windows 11 x64, rustc 1.98.1, dx (dioxus-cli) 0.7.11, `subsecond` and `dioxus-devtools` 0.7.10, eframe 0.36.2. Branch `feat/library-hot-boundaries`. Guide: [LIBRARY-HOTPATCH.md](../LIBRARY-HOTPATCH.md).

## What was found

In the ArtCraft Launcher, patches to UI code in a library crate compiled and loaded, the patch counter rose, and the screen did not change. On Windows, dx builds its table of old and new addresses from the executable's PDB public symbols, matched by name. Four of the launcher's boundary functions had internal linkage (`Static` in `dumpbin /symbols` of the rlib), so they had no public symbol and `subsecond::HotFn` kept calling the old code. Optimisation level, dx version and crate hash were ruled out by test. Exported forwarding functions fixed it (launcher commit `a18d9f83`), proven there by pixel diff for three of twelve boundaries.

## What was implemented

- `rust-ui-live-hot`: the `boundaries!` macro (exported, never-inlined functions called through the patch table; plain functions without the `hotpatch` feature), `connect`, `call` for function pointers, and a startup check. The check reads the executable's CodeView record, finds the matching PDB by its identifier, and looks up each boundary's address among the public symbols. It needs no `unsafe` and no new dependency: the PDB and PE readers are about 250 lines of safe Rust.
- `rust-ui-live boundaries`: prints the app's boundary report and exits with code 1 if any boundary is unpatchable.
- `rust-ui-live dev --sample egui-library --experimental-hotpatch`: a sample whose UI is in the library crate `examples/egui-library/ui`. The runner records a `boundaries` warning at session start.
- The runner's syntax gate now reads the functions inside a `boundaries! { ... }` block, so a body-only edit there is eligible for patching. Other macros stay opaque.

## Runs

All runs used the managed runner, one process, and frames captured by the app. `changed_pixels` is from `rust-ui-live frame --after SEQ`, out of 403,200 pixels (720 x 560).

Run 3 (one process, three patches):

| Edit | Boundary above it | Patch | Changed pixels | Bounds (x, y, w, h) |
| --- | --- | --- | --- | --- |
| Text in `live::page` body | `live::page`, exported | 1 | 184 | 61, 33, 40, 9 |
| Text in method `Demo::counter_row` | `live::page`, exported | 2 | 610 | 73, 98, 109, 10 |
| Text in `footer_body` | `footer_body`, private on purpose | 3 | 0 | none |

Run 4 (final code, one process, three patches): `live::card` text changed 2,034 pixels; `footer_body` changed 0; reverting `live::card` changed the same 2,034 pixels back.

In every run the check reported `live::page` as patchable and `footer_body` as unpatchable ("it has no public symbol (internal linkage)") before any edit: in the app's stderr, on screen, in the runner's `boundaries: warning` line, and in `rust-ui-live boundaries` (exit code 1). So the check predicted the one edit that did not reach the screen.

Runs 3 and 4 started from a warm dx build cache (build completed in about 5 s). [Decision 0002](../decisions/0002-code-hotpatch-and-frame-verification.md) recorded a library edit failing with `Missing rustc args for replay`; that did not occur here.

## Checks

Targeted, one Cargo process at a time, `-j 8`: tests for `rust-ui-live-hot` (13 unit, 3 doc), `rust-ui-live` (8), `rust-ui-live-library-ui` (1); Clippy with warnings denied for those and `rust-ui-live-library-demo`, with and without `hotpatch`; format check. No workspace build and no local CI. One slip: during run 1 an edit to the watched checkout started a runner rebuild while a test build was running, so two Cargo processes overlapped briefly.

## Not verified

- macOS and Linux. The macro and plain build are platform-neutral; the PDB check reports "unchecked" off Windows, and patching itself was not run there.
- A `.llvm.` suffixed symbol in a real build. The check treats it as unpatchable; only the unit test covers it.
- The launcher on this crate. Its hand-written wrappers are unchanged, and nine of its twelve boundaries are still checked by symbol only.
- A `pub` boundary in a private module in a real build. The check would report it if the compiler drops the symbol; that case was not built.
- Large PDBs with full debug information (the samples build with `debug = 0`), 32-bit targets and incremental-link thunks.
- The Windows stack-probe limit and wider patch safety remain open, as before.
