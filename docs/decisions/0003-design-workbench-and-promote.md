# Decision 0003: design workbench and promote

3 December 2026. Branch `feat/design-workbench`, stacked on `feat/hotpatch-verify` (PR #9). Status: proposed, measured on the egui sample only.

## Goal

Design a piece of UI live, in about a second per edit, against the real codebase and sample data. Then move the finished code into its real place, with proof that nothing broke. A Figma-like flow, but the design is real Rust.

## What was built

- **A component library for the sample.** The setting card moved from the egui sample's binary into `examples/egui-widgets` (`rust-ui-live-egui-widgets`). The sample app calls it. This is the layout real hosts use: an app binary over a UI library crate.
- **The workbench.** `examples/egui-workbench` is a tiny binary crate that depends on the real library. Each design file in `src/designs/` holds a draft function, a sample-data wrapper, and a destination line:

  ```rust
  // target: examples/egui-widgets/src/cards.rs :: setting_card
  ```

  The window has a fixed size, theme and sample data. Under `dx serve --hot-patch --features hotpatch`, each saved edit is patched into the running window. The workbench then captures the frame to `.local/workbench/NAME/frames/frame-NNNNN.png` and prints a pixel diff against the previous frame. `--snapshot DIR` draws the draft, then the real target function from the library, writes `draft.png` and `target.png`, and exits.
- **`rust-ui-live promote --design PATH`.** It reads the target line and splices the design's function (docs, attributes, signature and body) into the target file. The target keeps its own visibility. It does this on a new local branch `promote/FUNCTION-UNIXTIME`, then runs, with one Cargo process at a time and `-j 8 --locked`:
  1. `cargo check` on the target package and every workspace package that depends on it, found through `cargo metadata`;
  2. `cargo test` on the target package;
  3. the workbench snapshot, which renders the real promoted function with the same sample data;
  4. a pixel comparison of that render against the last live workbench frame (or a fresh draft render if there is none).

  When every step passes it commits the target file only, and never pushes. Otherwise it leaves the change uncommitted on the branch and prints the errors and how to discard it. Logs, a diff image and `report.json` go to `.local/promote/BRANCH/`. Exit code 0 means safe, 1 means a check failed, 2 means it could not start. `--dry-run` shows the plan and changes nothing.

## Measurements

Windows 11, dx 0.7.11, one Cargo process with eight jobs.

| Step | Result |
| --- | --- |
| First `dx serve` build of the workbench | 2.4 to 5.5 s (warm target folder) |
| Design edit saved to captured frame | median 0.89 s, range 0.87 to 0.96 s, 5 runs, same process; 144 to 153 changed pixels each |
| dx's own patch time | 850 to 941 ms |
| `promote`, safe path | 4.9 s in total: check 0.9 s, test 1.1 s, render 2.7 s, compare under 0.1 s. 0 of 187,200 pixels changed against the last workbench frame. Committed on a local branch. |
| `promote`, design calls a workbench-only helper | stopped after `cargo check` (0.4 s) with `cannot find function badge` at the target line. Nothing committed. |

These are warm-cache figures for small crates. PhotoCraft's check and test steps will take far longer.

## Limit found while measuring

**A function pointer stored in data is never patched.** The design registry holds `fn(&mut Ui)` pointers. Calling one directly kept running the original body after every patch, so the first five frames showed 0 changed pixels while dx reported success. Each call through the registry now goes through `subsecond::HotFn` (`hotpatch::call1`), which looks the address up in the jump table. This is in the same family as limit 2 in decision 0002. Any host that dispatches UI through tables of function pointers must do the same.

## PhotoCraft survey (read only)

- Screen code lives in the library crate `photocraft-ui-egui` (`crates/ui-egui`, about 200 modules). The `photocraft` app binary calls it. craft-ui comes from craft-libs as a **git** dependency pinned by revision.
- Panels are public free functions, for example `channels_panel::show(app: &mut PhotocraftApp, ui: &mut egui::Ui)`, `panels::toolbar`, `panels::status_bar` and `panels::right_dock`. Smaller helpers such as `layer_row_ui::label` take a `Painter` and plain values.
- The app can be built headless with sample data, which is what its own tests do: `PhotocraftApp::new(Session::new(), Services::default())` and then `app.run("file.new", json!({"width": 200, "height": 100}))`. A workbench can do the same, without real documents.
- So a PhotoCraft workbench is feasible as a binary crate that depends on `photocraft-ui-egui` and draws one panel with a sample app. Two constraints: designs that call `pub(crate)` helpers will not compile when promoted, and PhotoCraft's `[profile.dev]` already uses `opt-level = 1`, which suits the Windows stack-frame limit.

## dx 0.8 alpha and library crates (source read, not run)

- `dioxus-cli` 0.8.0-alpha.4 (27/11/2026) has a workspace hot-patch path. It replays the captured `rustc` command of each modified **workspace** crate and its workspace dependents, then links them into the patch. 0.7.11 has the same path. That is where its `Missing rustc args for replay` error, seen in decision 0002, comes from: the fat build had not captured arguments for that crate, presumably because Cargo found it fresh and did not run rustc. In 0.8 alpha.4 such a crate is skipped instead of failing the session.
- So library-crate patching may work in 0.8 when the fat build compiles the library. This is not measured. A **git** dependency such as craft-libs is never a workspace crate, so neither version can patch it. It needs a rebuild, or a local `[patch]` to a path checkout.
- For the workbench this matters less: the edited draft lives in the tip crate, so library code only changes at promote time, which rebuilds anyway.

## Limits of this version

- The splice is lexical: one module-level free function per design. Methods in `impl` blocks, several items, multi-line attributes and `use` lines are not moved. `cargo check` reports anything missing.
- The pixel gate compares against the last live frame. If the design was edited after that frame without being patched, promote reports the difference. That is intended: what you last saw is not what ships.
- The comparison renders the component in the workbench, not inside the full running app. A capture of the real app at the component's place on screen is not done yet.
- Only egui. The Iced sample has no workbench.

## Decision

- Keep the workbench and `promote` as the design-to-code path: a fast live loop in a tiny tip crate, and one command that moves the result and proves it with check, tests and pixels.
- Before PhotoCraft: Jeremy approves a workbench crate there (no edits made yet), measure the check and test cost of `photocraft-ui-egui`, and try dx 0.8 alpha for live edits to the library itself.
