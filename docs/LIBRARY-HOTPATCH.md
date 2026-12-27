# Hot-patch UI code that lives in a library crate

Many applications keep a thin shell (`main`, window, backend) in the binary crate and the drawing code in a library crate. This page shows how to make that library code update in the running app when you save. It takes about fifteen minutes.

Status: experimental. Qualified on Windows x64 with dx 0.7.11 and `subsecond` 0.7.10, on the `egui-library` sample ([record](validation/2026-12-06-library-boundaries.md)), and run on a private copy of one real application ([record](validation/2026-12-26-configured-apps.md)). Changed Rust still compiles; only the restart is avoided.

## The one thing to know first

A *boundary* is a function the app calls through the patch table. After a patch, the next call runs the new code. Everything the boundary calls is new too.

On Windows, dx finds the functions it can patch in the executable's PDB public symbols. A private function, a `pub(crate)` function, or a `pub` function in a private module can have no public symbol. If a boundary names one, the patch compiles and loads, the log says `Hot-patching`, and the screen does not change. Nothing reports an error.

`rust-ui-live-hot` removes that trap in two ways. Its `boundaries!` macro declares boundaries the compiler must export. And the app checks each boundary against its own PDB at startup and says which ones cannot be patched.

## 1. Add the crate and one feature

In the UI library crate, no feature and no `cfg` are needed:

```toml
[dependencies]
rust-ui-live-hot = { git = "https://github.com/Jeremy8776/rust-ui-live" }
```

In the application crate, add the same dependency and one development feature:

```toml
[features]
live = ["rust-ui-live-hot/hotpatch"]
```

Without the feature, every boundary is the plain function you wrote and `subsecond` is not compiled.

## 2. Declare the boundaries

Put them in one module of the library that is `pub` from the crate root:

```rust
// ui/src/lib.rs
pub mod live;

// ui/src/live.rs
rust_ui_live_hot::boundaries! {
    /// A free function.
    pub fn card(ui: &mut Ui, index: usize) {
        ui.label(format!("Card {index}"));
    }

    /// A method: take the receiver as the first argument and forward to it.
    pub fn dialogs(app: &mut App, ctx: &Context, host: &mut dyn Host) {
        app.dialogs(ctx, host)
    }
}
```

Call them as ordinary functions: `live::dialogs(self, &ctx, host)`. The method itself can stay private. Choose a few boundaries high in the UI tree (a page, a panel, a dialog layer), not one per widget. Arguments are plain names, and generics and `impl Trait` are not supported. `#[cfg]`, `#[cfg_attr]` and lint attributes on a boundary also apply to its compiled body. Put `#[track_caller]` or `#[target_feature]` on a function that the boundary calls instead.

## 3. Connect at startup

In the shell, once, after the window exists:

```rust
rust_ui_live_hot::connect(move || ctx.request_repaint());
rust_ui_live_hot::report_boundaries_to(run_dir.join("boundaries.json")); // optional
```

Then run the app with the Rust UI Live runner. It patches what it safely can, and rebuilds and restarts for the rest:

```sh
rust-ui-live dev --manifest-path path/to/Cargo.toml --package my-app \
  --experimental-hotpatch --patch-root path/to/ui/src --patch-features live \
  -- --live-session {session}
```

- `--patch-root` names a source directory whose function bodies may be patched. Repeat it for more directories. Edits anywhere else rebuild and restart.
- `--patch-features` adds Cargo features to patch builds only. If the app needs the feature to open its session at all, use `--features` instead, so that a normal rebuild has it too.
- Both options need `--experimental-hotpatch`. With `--restart-only` they are accepted and not used, so you can switch patching off without editing the rest of the command.
- `--live-session {session}` stands for your app's own argument. The app must open a Rust UI Live session at that path and capture frames ([integration](INTEGRATION.md)). The runner accepts a patch only when it sees a new frame.
- `--patch-timeout-ms` limits how long the app may take to show a patch. Compile time does not count, for a patch or for the first build.

The runner builds a private copy of the app's whole Cargo workspace. So a dependency written as a relative path to a folder outside the workspace is not supported: use an absolute path or a Git dependency. Links inside the workspace, and run directories with spaces in their path, are not supported either. In each case the runner says so and uses rebuild and restart.

You can also run dx yourself with `dx serve --hot-patch --features live`, without the runner's checks and fallback.

## 4. Check the boundaries

When a boundary is first called, the app looks it up in its PDB. A boundary that cannot be patched is printed to stderr, which dx shows in its log:

```
rust-ui-live: boundary `my_ui::footer_body` cannot be hot-patched: it has no public symbol (internal linkage).
```

`rust_ui_live_hot::unpatchable_boundaries()` returns the same list, so the app can show it on screen. If you wrote the report file, `rust-ui-live boundaries --report PATH` prints every boundary called so far and exits with code 1 if any is unpatchable. Visit the screens you care about first: a boundary is listed when it is first called.

## 5. Prove a change is live

A `Hot-patching` line, a rising patch counter or a new frame is not proof. Compare pixels. If the app has a Rust UI Live session with frame capture ([integration](INTEGRATION.md)):

```sh
rust-ui-live frame --session RUN/session.json --capture   # note "seq"
# edit a function body under a boundary, save, wait for the patch
rust-ui-live frame --session RUN/session.json --after SEQ
```

`changed_pixels` must be above zero and `bounds` must be where you edited. Zero changed pixels after a drawing edit means the boundary above your edit was not remapped, or the edited part is not visible. A logic-only edit can correctly change none. `rust-ui-live dev` makes this comparison for you after each patch.

## When you still need a restart

- A struct, enum or function signature changed. New code would read old state with the wrong layout.
- The body of a `const fn` changed. It can decide a type's layout, for example an array length.
- A file, dependency, Cargo feature or `build.rs` changed.
- An item declared inside a function (a `const`, `use`, `enum` or inner `fn`) changed. An unchanged one does not matter.
- The edit is not under any boundary, or it is in a crate outside the workspace.
- The edit is in the shell above the first boundary, such as `main` or window setup.

A type error does not end patching for the run. The runner pauses patching and builds with Cargo. If Cargo reports the error too, fix it and save: patching resumes after the build and restart. If Cargo succeeds, the patch tool was at fault and patching stays off until you start a new run.

## Rules for code under a boundary

- **No `thread_local!`.** On Windows, a thread-local reached by patched code crashes the patch library. Use a `static` atomic, or state owned by the app and passed in.
- **Do not keep state in a `static` of the UI crate.** Patched code gets its own copy. Keep state in the struct the shell owns.
- **Keep stack frames small.** With the released dx (0.7.12 and earlier), patched functions with frames over 4 KiB crash on Windows. A [locally built dx with a one-line fix](validation/2026-12-26-windows-stack-frames.md) does not have this limit. Set `opt-level = 1` for the UI crate in `[profile.dev.package.NAME]`.
- **Pass function pointers, never closures**, if you use `rust_ui_live_hot::call` for a boundary held as a pointer. That form is not exported for you: read the startup check.

## Try it

```sh
cargo build -p rust-ui-live --locked -j 8
./target/debug/rust-ui-live dev --sample egui-library --experimental-hotpatch
```

Edit a body in `examples/egui-library/ui/src/live.rs` and save. The sample also keeps one private boundary on purpose, `footer_body`, so you can see the warning and see that an edit there does nothing.

## Worked example: the ArtCraft Launcher

The launcher keeps its UI in `crates/ui-egui` and its shell in `apps/artcraft-launcher`. Twelve functions were boundaries. Four of them (`dialogs`, `table`, `details_drawer`, `glyph_shapes`) had internal linkage, so their patches loaded and nothing changed. The fix (launcher commit `a18d9f83`) added a `pub` module of hand-written forwarding functions and named those at each call site:

```rust
// crates/ui-egui/src/live_boundaries.rs, compiled only in the live build
pub fn dialogs(this: &mut LauncherUi, ctx: &Context, host: &mut dyn Host) {
    this.dialogs(ctx, host);
}

// crates/ui-egui/src/app.rs, at the call site
#[cfg(feature = "live-ui-hotpatch")]
{
    type Dialogs = fn(&mut LauncherUi, &egui::Context, &mut dyn Host);
    subsecond::HotFn::current(crate::live_boundaries::dialogs as Dialogs).call((self, &ctx, host));
}
#[cfg(not(feature = "live-ui-hotpatch"))]
self.dialogs(&ctx, host);
```

With this crate, the module body goes inside `boundaries! { ... }` and the call site becomes one line in both builds: `live_boundaries::dialogs(self, &ctx, host);`. The launcher also replaced a `thread_local!` with a static atomic for the reason above. It has not been moved to this crate yet.
