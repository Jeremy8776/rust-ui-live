# Native launcher development entry point

Use the real desktop shell when testing source edits. The isolated wrapper in this folder discards backend commands, never detects installed apps and leaves statuses at `Checking…`; it is not a substitute for the native app.

This local integration was compiled against launcher main `b66948621694f54593a35aeb134269eb07d6d070` (0.20.7), using the launcher's existing UI, backend, catalogue, fonts and custom title bar. The operator confirmed that the native baseline was the expected UI. The normal development bootstrap uses targeted rebuild and restart. A separate experiment applied two edits to the view button in place. The [validation record](../../docs/validation/2026-12-03-native-launcher-startup.md#experimental-same-window-hot-reload) describes the tested boundary, timings, and the remaining work to connect it to the normal bootstrap.

## One-time opt-in integration

1. Use a separate launcher development checkout. Add `live-ui = ["dep:rust-ui-live-core"]` under the desktop package's `[features]` and an optional path dependency on this repository's `crates/core`. Resolve that dependency relative to the desktop package's manifest; there is no universal relative path between two checkouts. Keep the default production features unchanged.
2. Copy [native_live.rs](native_live.rs) to `apps/artcraft-launcher/src/live_ui.rs`. Declare it with `#[cfg(feature = "live-ui")] mod live_ui;`. This module locates the checkout from the desktop package's compile-time manifest directory.
3. At the start of `main`, under the same feature, call `live_ui::bootstrap()`. Return success for `Ok(true)`, continue for `Ok(false)`, and report/return failure for `Err`. The supervised child has `--ui-live-session PATH`, so it does not start another watcher. Existing helper modes retain their argument handling.
4. Add a feature-gated `Option<live_ui::LiveSession>` to `Shell`. Initialise it after `launcher.open(...)` with `LiveSession::start(&cc.egui_ctx)?`. Include `None` in other initialisers and tests.
5. At the start of `Shell::logic`, call the shell's existing `quit(ctx)` and return when the session's `closing()` is true. After the existing native UI call in `Shell::ui`, call `observe(&self.launcher.ui, ui.ctx())` on the session. Continue using the shell's normal save and shutdown paths.
6. For this feature, make `settings_file::path` return `live_ui::settings_path()`. Keep the normal path otherwise. The trial copies preferences into this isolated profile once; it does not replace installed application settings. Make the existing portable-path helper conditional on `any(test, not(feature = "live-ui"))` if otherwise unused.
7. After restoring settings, disable `auto_update` and `close_to_tray` in this development variant. This prevents automatic installs during the trial and makes window close end its watch session. It still uses the real backend: explicit install/open/update controls remain real actions.

8. Keep the launcher's normal persisted geometry. For `live-ui` on Windows, replace the `Shell::ui` call to `framework::before_ui(ui.ctx(), frame)` with `live_ui::before_ui(ui.ctx(), frame)`. Add `craft-ui` and `craft-window` as optional workspace dependencies selected by `live-ui`. This keeps native hit testing and skips the first-frame monitor fit that can maximise a restored split-screen window. Keep using the app's regular framework hook outside the development variant.

Build the CLI first, then build only the desktop package with `--features live-ui -j 8`. Set `RUST_UI_LIVE_CLI` to the CLI executable path and `RUST_UI_LIVE_TARGET_DIR` to the desired absolute Cargo target directory at build time. The prototype embeds these development-machine locations; moving the checkout or tool requires rebuilding it. The existing `ARTCRAFT_CATALOG_DIR` may point at the host's verified offline catalogue. These are integration/build settings, not user-facing product controls.

## Open and edit

Open this development executable with no arguments. It starts the Rust runner and exits the bootstrap process. The runner builds the same desktop package with `--features live-ui`, starts a supervised copy and watches the desktop/UI source directories. The resulting window is the actual native launcher. The installed test executable is not overwritten or automatically attached.

Session logs are under the checkout's `.local/live-ui-runs`; `.local/live-ui-last-session.json` identifies the latest run without exposing its access token. Closing the native development window normally creates the runner's stop marker. A runner-requested close during a rebuild does not create that marker.

## Limits

The local Windows trial compared the launcher’s outer window bounds before and after reopening. Using the geometry hook restored the recorded split-screen position and size. Different monitor layouts and Windows Snap group membership still require separate validation.

This is an explicit host integration, not attachment to any arbitrary executable. Source edits still compile. Host persistence restores saved preferences; in-memory searches, open drawers and scroll position are not yet qualified. Physical appearance and interaction are checked by the operator; protocol observations alone do not prove them. No launcher upstream PR or release is implied by this recipe.
