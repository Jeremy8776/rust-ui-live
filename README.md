<p align="center">
  <img src="docs/art/banner.svg" alt="Rust UI Live. Edit the code. Save. The running app changes. One line of code is edited, Ctrl and S go down, and the button in the name changes." width="100%">
</p>

# Rust UI Live

**Edit Rust UI code. Save. See the app update.**

Rust UI Live provides a development loop for editing an application's real UI source in your normal editor, including edits made by an LLM. Saved changes stay in those source files, ready for your normal Git workflow.

The goal is a React Fast Refresh / SwiftUI-style experience across Rust GUI frameworks. Today, egui and Iced examples support live presentation values and source rebuild/restart. Experimental code hot-patching is available on Windows for the egui samples and for your own egui app, including UI code that lives in a library crate. Existing applications need a [one-time integration](docs/INTEGRATION.md); wider framework support remains qualification work.

## Start

Requires Rust 1.95 or later, Cargo and your toolkit's native dependencies. From the checkout:

```sh
cargo build -p rust-ui-live --locked -j 8
./target/debug/rust-ui-live dev --sample egui
```

The examples below use executable paths that work in a Unix shell or PowerShell; on Windows the executables have an `.exe` extension. The development runner itself uses native Rust process and filesystem APIs.

Keep the window open and edit `examples/egui-preview/src/main.rs` or `examples/egui-preview/src/cards.rs`. Save to rebuild and restart the preview. A failed build leaves the working preview open; fix the code and save again.

Use `--sample iced` for the Iced example. Run the built CLI directly so a wrapping `cargo run` does not compete with the runner's own builds. Each build targets one package with eight jobs.

The runner prints its session directory. You can reuse that directory after the run ends. Use another `--run-dir PATH` for a second session at the same time. Stop with Ctrl+C, a `stop` file in that directory, or by closing the app's window. An unsaved presentation preview is left open for you to save or revert. With code hot-patching, the runner also stays until you do; press Ctrl+C again, or create the `stop` file again, to stop it at once.

## Try code hot-patching

On Windows, install the measured patch tool once if needed:

```sh
cargo install dioxus-cli@0.7.11 --locked -j 8 --features disable-telemetry,no-downloads --root .local/tools
./target/debug/rust-ui-live dev --sample egui --experimental-hotpatch
```

Eligible function-body and drawing edits can update the same running process. Changed Rust still compiles. The managed runner checks eligibility before passing an edit to the patcher, and requires a newer captured frame to acknowledge the update. It then reports how many pixels changed and where. Zero is normal for a logic-only edit; after a drawing edit it means the change did not reach the screen.

This adapter is experimental and Windows only. It has been run on the egui samples and on one real application's UI. Declared type/signature changes, edits outside the configured source and unsupported cases use rebuild/restart. The syntax check is not a memory-safety proof; broader patch safety remains open. The released dx also crashes on Windows when a patched function has a stack frame over 4 KiB; a [tested local fix](docs/validation/2026-12-26-windows-stack-frames.md) is available. See [the procedure and limits](docs/decisions/0004-ordered-live-update-fallbacks.md).

### UI in a library crate

Most applications keep their drawing code in a library crate, not in `main.rs`. That works, with one condition: on Windows the patch tool can only swap a function that has a public symbol. A private function used as a patch point is skipped without an error, so the patch loads and the screen does not change.

`rust-ui-live-hot` handles this. Declare patch points with its `boundaries!` macro, and the app checks them against its own symbols when it starts:

```sh
./target/debug/rust-ui-live dev --sample egui-library --experimental-hotpatch
```

Edit a function body in `examples/egui-library/ui/src/live.rs` and save. The sample keeps one private boundary on purpose so you can see the warning. `rust-ui-live boundaries --session PATH` lists every boundary and fails if one cannot be patched. To use it with your own application, name its UI source with `--patch-root` and follow the [one-page guide](docs/LIBRARY-HOTPATCH.md).

## How updates fall back

| Change or outcome | Next action |
| --- | --- |
| Registered presentation values | Validate and reload in the running app without compiling Rust. |
| Eligible code edit with experimental patching enabled | Compile a patch and wait for the app's captured-frame acknowledgement. |
| Half-finished save (invalid Rust) with patching enabled | Keep the app and patch session, and wait for the next save. |
| Valid edit that cannot be patched, such as a type, signature or `const fn` body change | Build normally, restart, then resume patching. |
| Edit that the patch compiler rejects, such as a type error | Pause patching and build normally. If Cargo also fails, keep the app; patching resumes after the next successful build and restart. If Cargo succeeds, the patch tool was at fault: restart and disable patching for this run. |
| Patch timeout, or the patch tool or app exits | Disable patching for this run and build the affected package normally. |
| Unsupported host or missing patch tool | Build the affected package normally. |
| Successful build | Restart after protecting unsaved previews; the host restores its supported state. |
| Failed build | Print the compiler errors, keep the previous preview and wait for a corrected save. |
| Failed sample restoration or app startup | Try bounded recovery, including a sample cold start with a state backup or the last verified executable. |
| App window closed normally | End the run. A crash is recovered instead. |

A normal close means that the app exits with success and has removed its session manifest. With code hot-patching, dx launches the app, so the runner reads the exit result from its log. Without that result, the exit counts as a crash.

Use `--restart-only` to select rebuilding explicitly, `--dx PATH` for a different patch-tool location, or `--patch-timeout-ms N` to change the acknowledgement deadline. Decisions are printed and recorded in `RUN_DIR/updates.jsonl`; compiler and app logs are stored beside it. Recovery does not repeatedly restart a broken app.

General application state belongs to the host. An on-disk recovery executable can predate in-memory patches. Native GUI trials have run on Windows; platform and framework qualification is recorded in [validation](docs/validation/2026-12-03-ordered-fallbacks.md).

## Edit visual values and inspect the result

The sample runner creates `live.json` in its session directory. Save changes to colours, text size, spacing, sidebar width, heading or visibility to update the running UI without compilation. Invalid saves keep the last valid values.

For the default egui session, inspect the app or request a captured frame from another terminal:

```sh
./target/debug/rust-ui-live inspect --session .local/dev-rust-ui-live-demo/session.json
./target/debug/rust-ui-live frame --session .local/dev-rust-ui-live-demo/session.json --capture
```

Use the session path printed for your run. `describe`, `preview`, `undo`, `revert`, `save` and `close` provide optional editing controls; modifying commands require the current revision returned by `inspect`. Frame capture is currently implemented for egui. [Protocol and persistence](docs/PROTOCOL.md).

## Development checks and optional helpers

The live development workflow requires Rust and Cargo; experimental patching additionally uses dx. Python and PowerShell scripts are optional development utilities:

| Helper | Purpose |
| --- | --- |
| Rust `dev_smoke` example | Checks the runner's build, restart and recovery lifecycle without a GUI. |
| `scripts/smoke.py` | Checks the actual egui or Iced window through the local protocol, including saved values, conflicts, geometry where supported and same-process input preservation. |
| `scripts/package.ps1` | Creates an unsigned Windows ZIP of prebuilt sample executables and their notices. |
| `scripts/notices.py` | Collects dependency licence notices for that ZIP; called by the packaging helper. |

The older PowerShell source watcher has been removed because the Rust `dev` runner replaces it. See [development commands](docs/DEVELOPMENT.md) for targeted tests, native GUI checks and packaging prerequisites.

Keep session manifests private: they contain local access tokens. The examples use isolated sample content; integration with installed applications and broader toolkit support remain separate work.

[Integration](docs/INTEGRATION.md) | [Library hot-patching](docs/LIBRARY-HOTPATCH.md) | [Live workflow](docs/LIVE-WORKFLOW.md) | [Architecture](docs/ARCHITECTURE.md) | [Roadmap](ROADMAP.md) | [Contributing](CONTRIBUTING.md)

[MIT](LICENSE). Dependency licences remain their own.
