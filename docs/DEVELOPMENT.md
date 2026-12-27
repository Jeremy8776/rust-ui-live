# Development checks and optional utilities

Use one targeted Cargo process at a time with `-j 8` on the originating Windows machine. The live runner and its lifecycle check use Rust directly. GUI validation and binary packaging are separate optional tasks.

## Rust checks

From the checkout, run the checks for the packages affected by your change:

```sh
cargo test -p rust-ui-live-core --locked -j 8
cargo test -p rust-ui-live --locked -j 8
cargo test -p rust-ui-live-demo --locked -j 8
cargo test -p rust-ui-live-hot --locked -j 8
cargo test -p rust-ui-live-library-ui --locked -j 8
cargo test -p rust-ui-live-iced --locked -j 8
cargo clippy -p rust-ui-live --all-targets --locked -j 8 -- -D warnings
```

The `hotpatch` feature is off by default. On Windows, also check it for the packages that have it (`rust-ui-live-hot`, `rust-ui-live-demo`, `rust-ui-live-library-demo`):

```sh
cargo clippy -p rust-ui-live-hot --all-targets --features hotpatch --locked -j 8 -- -D warnings
```

CI does this on Windows, and compiles the packages with the minimum Rust version declared in `Cargo.toml`. On macOS and Linux it tests and lints only the core, the CLI and `rust-ui-live-hot`, with default features.

Build the CLI and standalone lifecycle check, then run the check directly:

```sh
cargo build -p rust-ui-live --locked -j 8
cargo build -p rust-ui-live --example dev_smoke --locked -j 8
./target/debug/examples/dev_smoke
```

This check uses a CPU-only host to exercise unsupported adapter fallback, initial build errors, explicitly selected Cargo features across rebuilds, startup recovery, dirty-preview protection, restored state, failed-build retention and shutdown. It creates isolated files under `.local`. It does not replace the native GUI integration check below. CI runs the relevant targeted tests, formatting, lint and lifecycle check; [validation records](validation/2026-12-03-ordered-fallbacks.md) distinguish local runs from CI.

CI also resolves a temporary project that depends on `rust-ui-live-core` and `rust-ui-live-hot` without this repository's lockfile. It compiles nothing. It fails if a version that those crates need can no longer be resolved, for example after a yank.

## Existing application development builds

An existing executable does not automatically identify its checkout or provide a live session. Integrate the runtime into the application's normal development entry point, retain its real UI and backend, and honour the runner's Close request. The application owns saving and restoring its state. A separate preview stage is optional.

Pass development-only Cargo features with `dev --features FEATURE_LIST`; the runner preserves them during rebuilds and includes them in an eligible patch build. For example:

```sh
./target/debug/rust-ui-live dev --manifest-path path/to/app/Cargo.toml --package my-app --features live-ui -- --live-session {session}
```

Here `--live-session` is an example of an argument implemented by the host, not a flag supplied automatically to arbitrary applications. A development build can bootstrap this command when opened, then register its supervised child with the supplied session path. That integration still needs qualification for each host. Code changes in unqualified hosts use the rebuild/restart path and still compile.

## Optional native GUI integration check

`scripts/smoke.py` requires Python 3 and a Windows graphical session. It launches the real egui or Iced sample and uses its local editing protocol and app-reported status. It tests discovery, atomic preview batches, refinement, undo/save/revert, stale revisions, invalid values/files, external-edit conflicts, 30 same-process saves retaining sample input, and saved values in a fresh process.

Build the CLI and each selected sample first, then run the checks one at a time:

```sh
cargo build -p rust-ui-live --locked -j 8
cargo build -p rust-ui-live-demo --locked -j 8
cargo build -p rust-ui-live-iced --locked -j 8
python scripts/smoke.py --framework egui
python scripts/smoke.py --framework iced
```

The script currently selects Windows `.exe` files. Its timings end at an app-reported egui layout pass or Iced view construction. They are not physical-display latency or pixel-diff measurements. Output and logs stay under `.local/check-*`.

## Optional Windows binary ZIP

`scripts/package.ps1` requires PowerShell, Python 3 for notice collection, Cargo's locked offline dependency metadata and the three prebuilt Windows executables. Build these packages first:

```sh
cargo build -p rust-ui-live --locked -j 8
cargo build -p rust-ui-live-demo --locked -j 8
cargo build -p rust-ui-live-iced --locked -j 8
```

Then, in PowerShell:

```powershell
./scripts/package.ps1
```

The helper assembles an unsigned development ZIP under `.local/dist`, including sample configuration, launchers, the project licence, collected dependency notices and a SHA-256 sidecar. `scripts/notices.py` is part of that pipeline and must remain available beside the packaging helper. It copies dependency notices from the locally cached Windows dependency graph.

The ZIP supports running the prebuilt samples and editing presentation values. Editing Rust source requires the source checkout and Rust toolchain. Packaging is separate from the live development loop and does not publish a release or create a signed installer.

## Removed prototype

The PowerShell source watcher has been superseded by `rust-ui-live dev` and removed. Use the [README](../README.md) for the native runner and its ordered fallback procedure. Its older results remain in historical validation records.
