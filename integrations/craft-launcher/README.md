# ArtCraft Launcher preview trial

For source edits in the actual desktop application, use the [native development entry point](NATIVE.md). The wrapper below is an isolated presentation experiment and cannot validate installed-app statuses or the normal app-start workflow.

This wrapper hosts the launcher's actual `LauncherUi`, fonts, theme tokens and widgets. Its in-memory backend discards every command. It does not discover installed apps, update them, save launcher preferences or replace an installed executable. The preview catalogue is the launcher's signed build-time catalogue.

The trial defines six explicit properties: native viewport width/height, existing theme choice, text scale, grid/table view and compact density. It retains one `LauncherUi` across presentation changes. It is a development integration, not automatic attachment to a running launcher.

## Set up with Cargo

Use an existing clean launcher checkout. This template matches the pinned egui/winit forks in P0-1 `d837f12` and P0-2 `a49af65`; check the host's current dependencies before using another revision. The PRs conflict, so they were tested separately.

1. Create `.local/launcher-trial` under Rust UI Live and copy `Cargo.toml.example` there as `Cargo.toml`.
2. Replace `/path/to/craft-launcher` in its two dependencies with your checkout path. Use forward slashes in TOML, including on Windows. The wrapper and core paths already resolve relative to `.local/launcher-trial`.
3. Build the wrapper with `cargo build --manifest-path .local/launcher-trial/Cargo.toml -j 8`. The first build creates its own lockfile. Later runner builds use `--locked`. The host fetches and verifies its signed catalogue and icons at build time; its existing `ARTCRAFT_CATALOG_DIR` option supports an offline snapshot.
4. Create `.local/launcher-preview` and copy this folder's `live.json` there. Build the Rust UI Live CLI, then run it directly:

```sh
./target/debug/rust-ui-live dev --manifest-path .local/launcher-trial/Cargo.toml --package rust-ui-live-launcher-trial --run-dir .local/launcher-preview --watch /path/to/craft-launcher/crates/ui-egui/src -- --config "{run}/live.json" --session "{session}"
```

Append `--route /settings/appearance` after the application arguments to open Appearance. Save `.local/launcher-preview/live.json`, or use the editing CLI with its `session.json`. Source saves in the explicitly watched launcher directory still compile. Run only one Cargo process at a time.

The wrapper does not restore UI state after a source restart. Presentation changes keep the existing UI instance; the generic runner's state handoff is separately tested with a CPU-only host and with the sample integrations. No script interpreter is required for this setup or runtime.

## Repeat the native check

Build `cargo build -p rust-ui-live --example launcher_trial --locked -j 8`, then run the compiled `launcher_trial` example directly with the wrapper executable and the exact launcher commit as its two arguments. The check creates isolated files under `.local`, uses direct authenticated editing calls, launches native windows and closes only its own processes. It reports layout/viewport observations, not screenshots or physical display latency.
