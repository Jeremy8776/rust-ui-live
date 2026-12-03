# Rust UI Live

**Edit. Save. See it change.**

Live UI development for Rust. Change supported presentation values in your normal editor while the actual application stays open, or use the direct CLI for temporary previews, undo and explicit save.

**Working development version:** native egui and Iced examples, a framework-independent core, local editing controls and a Windows source-save rebuild runner. No computer use is required. See [validation](docs/validation/2026-12-03-v01.md) for evidence and limits.

## Start

Requires Rust 1.95 or later for a source checkout. On Windows, this starts a native preview and watches Rust source saves:

```powershell
.\scripts\watch-source.ps1
```

It builds targeted packages with eight jobs, copies the running executable away from Cargo's output, and keeps the old preview on build failure. Saved sample input is restored after successful rebuilds. Unsaved presentation previews must be saved or reverted before the runner replaces the process.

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

All modifying commands require `--revision`. Rejected commands exit 1 with JSON diagnostics. Usage/connection failures exit 2. Manual saves and connected tools use the same core. [Protocol and persistence details](docs/PROTOCOL.md).

## Rust source versus presentation files

Presentation values reload in the same process. `.rs` changes still compile: the Windows source runner performs build/restart with failure recovery, rather than pretending that Rust code can be interpreted without a compiler. Arbitrary host apps must supply their own state-restoration policy; the examples restore only sample input.

This is an integration library, not an automatic attachment tool for arbitrary installed binaries. [Add it to an application](docs/INTEGRATION.md).

## Build and check

Use one Cargo process at a time on the originating Windows machine:

```powershell
cargo test -p rust-ui-live-core --locked -j 8
cargo test -p rust-ui-live-demo --locked -j 8
cargo test -p rust-ui-live-iced --locked -j 8
cargo build -p rust-ui-live --locked -j 8
cargo build -p rust-ui-live-demo --locked -j 8
cargo build -p rust-ui-live-iced --locked -j 8
python scripts/smoke.py --framework egui
python scripts/smoke.py --framework iced
.\scripts\package.ps1
```

The last command creates an unsigned portable Windows development ZIP under `.local/dist`, with both previews and the CLI. It needs no Rust installation to run. It is not a signed installer or a crates.io release.

## Status and limits

Windows x64 has been exercised. Other platforms are unqualified. Direct observations identify egui layout passes or Iced view construction, not physical display latency or pixel-level screenshot verification. Saving detects observed external edits, but is not a transaction with arbitrary non-cooperating editors during the final filesystem rename. Keep session manifests private; they contain local access tokens.

ArtCraft adoption, a hot-patching backend and further adapters remain separate work. Nothing in an installed Craft application is modified by these examples.

[Roadmap](ROADMAP.md) | [Live workflow](docs/LIVE-WORKFLOW.md) | [Architecture](docs/ARCHITECTURE.md) | [Existing tools](docs/EXISTING-TOOLS.md) | [Contributing](CONTRIBUTING.md)

[MIT](LICENSE). Dependency licences remain their own.
