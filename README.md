# Rust UI Live

**Edit. Save. See it change.**

Live UI development for Rust. Change supported presentation values in your normal editor while the actual application stays open, or use the direct CLI for temporary previews, undo and explicit save.

**Working development version:** native egui and Iced examples, a framework-independent core, local editing controls and a native Rust source-save runner. No Python, PowerShell or computer use is required for the development workflow. See [validation](docs/validation/2026-12-03-v01.md) and the [portable runner and launcher trial](docs/validation/2026-12-03-portable-runner.md) for evidence and limits.

## Start

Requires Rust 1.95 or later and the native dependencies for your GUI toolkit. From this checkout, build the CLI once, then run it directly:

```sh
cargo build -p rust-ui-live --locked -j 8
./target/debug/rust-ui-live dev --sample egui
```

Use `--sample iced` for Iced. The runner uses direct Rust process and filesystem APIs, builds one targeted package with eight jobs, copies the running executable away from Cargo's output, and keeps the old preview on build failure. Saved sample input is restored after successful rebuilds. Unsaved presentation previews must be saved or reverted before replacement. Stop with Ctrl+C or a `stop` file in the printed run directory. A dirty preview remains open on stop.

Run the compiled CLI directly: wrapping `dev` in `cargo run` would leave another Cargo process active while it needs to build. For another integrated host, see `rust-ui-live dev --help` and [integration](docs/INTEGRATION.md).

For a simple presentation-only session:

```powershell
New-Item -ItemType Directory .local -Force
Copy-Item examples/egui-preview/live.json .local/live-v01.json
cargo build -p rust-ui-live --locked -j 8
cargo build -p rust-ui-live-demo --locked -j 8
.\target\debug\rust-ui-live-demo.exe --config .local/live-v01.json --session .local/egui.session.json
```

Edit `.local/live-v01.json` and save. Colours, text size, spacing, sidebar width, heading and visibility update without compilation. The `fixture` field selects isolated populated, empty, loading or error content. Invalid or incomplete saves retain the last valid settings.

Use `rust-ui-live-iced` instead of `rust-ui-live-demo` for the Iced example, with a different session path. Both accept the same document. These are real toolkit widgets; identical pixels are not promised.

## Direct editing controls

Use the CLI built above from another terminal. The running preview is an executable, so it does not keep a Cargo process alive:

```powershell
.\target\debug\rust-ui-live.exe inspect --session .local/egui.session.json
.\target\debug\rust-ui-live.exe preview --session .local/egui.session.json --revision 1 --set sidebar_width=200 --set row_spacing=22
```

Use the **actual** `state.revision` returned by inspection. The response contains a new revision for the next command.

| Command | Effect |
| --- | --- |
| `describe` | Property IDs, types, units, bounds and choices |
| `inspect` | Current values, revision, diagnostics and latest app observation |
| `preview` | Validate and apply a temporary batch; the file stays unchanged |
| `undo` | Reverse the last unsaved batch |
| `revert` | Discard the preview and return to the current file |
| `save` | Persist the preview after external-change checks |
| `close` | Ask the development app to close, refusing an unsaved preview |
| `frame` | Wait for the app's next captured frame; print it with a pixel diff against the previous one |

All modifying commands require `--revision`. Rejected commands exit 1 with JSON diagnostics. Usage/connection failures exit 2. Manual saves and connected tools use the same core. [Protocol and persistence details](docs/PROTOCOL.md).

## Rust source versus presentation files

Presentation values reload in the same process. `.rs` changes still compile: the Rust runner performs build/restart with failure recovery. An experimental `hotpatch` feature on the egui sample patches function bodies into the running process through Dioxus subsecond in about 1.3 s, with known limits; see [decision 0002](docs/decisions/0002-code-hotpatch-and-frame-verification.md). Arbitrary host apps must supply their own state-restoration policy; the examples restore only sample input.

This is an integration library, not an automatic attachment tool for arbitrary installed binaries. [Add it to an application](docs/INTEGRATION.md).

## Build and check

Use one Cargo process at a time. The runner check is a Rust executable and needs no graphical session:

```sh
cargo test -p rust-ui-live-core --locked -j 8
cargo test -p rust-ui-live --locked -j 8
cargo test -p rust-ui-live-demo --locked -j 8
cargo test -p rust-ui-live-iced --locked -j 8
cargo build -p rust-ui-live --locked -j 8
cargo build -p rust-ui-live-demo --locked -j 8
cargo build -p rust-ui-live-iced --locked -j 8
cargo build -p rust-ui-live --example dev_smoke --locked -j 8
./target/debug/examples/dev_smoke
```

The older Python GUI smoke driver and PowerShell watcher remain historical test/prototype helpers. The optional `scripts/package.ps1` creates an unsigned Windows development ZIP under `.local/dist`; it is not the cross-platform workflow or a signed release.

## Status and limits

The runner targets Windows, macOS and Linux; qualification is recorded per platform in the validation notes. Native GUI smoke checks have run on Windows. Other GUI/platform combinations remain unqualified. Direct observations identify egui layout passes or Iced view construction, not physical display latency or pixel-level screenshot verification. Saving detects observed external edits, but is not a transaction with arbitrary non-cooperating editors during the final filesystem rename. Keep session manifests private; they contain local access tokens.

ArtCraft adoption, a hot-patching backend and further adapters remain separate work. Nothing in an installed Craft application is modified by these examples.

[Roadmap](ROADMAP.md) | [Live workflow](docs/LIVE-WORKFLOW.md) | [Architecture](docs/ARCHITECTURE.md) | [Existing tools](docs/EXISTING-TOOLS.md) | [Contributing](CONTRIBUTING.md)

[MIT](LICENSE). Dependency licences remain their own.
