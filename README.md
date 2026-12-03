# Rust UI Live

**Edit. Save. See it change.**

Live UI development for Rust applications. Keep the window open while changing supported colours, spacing, text sizes and layout values in your usual editor.

**Status: early development.** The first slice contains a framework-independent settings loader and a compiled native egui example. Broader framework support and Rust-source hot-patching remain planned. This is not a finished v1 or an ArtCraft integration.

## Try the native example

Requires Rust 1.95 or later. From the repository root:

```sh
cargo run -p rust-ui-live-demo --locked -j 8
```

Open [examples/egui-preview/live.json](examples/egui-preview/live.json), change a value and save. The example polls that one bounded file every 100 ms in a worker thread. It keeps the last valid settings after incomplete or invalid saves and shows the reason in the window.

Try `sidebar_width: 200` or `row_spacing: 22`. Enter some text, increase the counter or scroll first to check that your place survives. Colours use `#RRGGBB` strings.

```sh
cargo run -p rust-ui-live-demo --locked -j 8 -- --describe
cargo run -p rust-ui-live-demo --locked -j 8 -- --config path/to/live.json
cargo run -p rust-ui-live-demo --locked -j 8 -- --no-watch
cargo run -p rust-ui-live-demo --locked -j 8 -- --config .local/live.json --status-file .local/status.json
```

`--describe` prints supported property IDs, types, units and bounds without opening a window. `--no-watch` loads once, with a Reload now button. You can also run the compiled executable directly. For experiments, copy the checked-in settings to an ignored `.local` folder and pass its path with `--config`.

`--status-file` writes optional local JSON with accepted values, revision, diagnostics, sample state and the last completed egui layout pass. Tools can read that file directly; no computer use or screen control is required. A layout-pass report is not screenshot or pixel-level evidence.

## What updates live?

| Change | Update path |
| --- | --- |
| Registered values in an external presentation file | Validate and reload; no Rust compile |
| New Rust widgets, logic or hard-coded layout in `.rs` files | Compile; a future compatible backend may hot-patch, otherwise rebuild |

Each application needs an initial integration and build. The example uses real egui widgets. It does not attach to arbitrary applications or reload Rust source. Manual edits and compatible development tools use the same file/reload path.

The core contains no GUI types. Iced is the next framework proof; broader implementation support will only be claimed after it runs.

## Development

```sh
cargo test -p rust-ui-live-core --locked -j 8
cargo test -p rust-ui-live-demo --locked -j 8
cargo build -p rust-ui-live-demo --locked -j 8
```

On the originating Windows machine, use one Cargo process at a time and avoid workspace-wide builds. The example uses the lighter OpenGL backend.

See the [first-slice validation record](docs/validation/2026-12-03-first-slice.md) for completed checks and remaining limits.

- [Roadmap](ROADMAP.md)
- [Build plan](docs/BUILD-PLAN.md)
- [Live workflow](docs/LIVE-WORKFLOW.md)
- [Architecture](docs/ARCHITECTURE.md)
- [Existing tools](docs/EXISTING-TOOLS.md)
- [First-slice decision](docs/decisions/0001-small-file-driven-proof.md)
- [Contributing](CONTRIBUTING.md)

## Licence

[MIT](LICENSE). Dependency licences remain their own. Rust UI Live is an independent personal project; ArtCraft is a proposed future pilot.
