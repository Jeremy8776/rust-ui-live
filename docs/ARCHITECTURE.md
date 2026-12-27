# Architecture

The first version implements a shared loader, editing session, local runtime and CLI, with native egui and Iced examples. This is a host integration library rather than a replacement GUI framework.

```mermaid
flowchart LR
    Editor[Normal editor] --> File[Presentation file]
    CLI[Direct CLI] --> Runtime[Local runtime]
    File --> Runtime
    Runtime --> Values[Validated snapshot]
    Values --> Egui[Real egui app]
    Values --> Iced[Real Iced app]
    Egui --> Observation[App layout or view report]
    Iced --> Observation
    Observation --> CLI
```

- `rust-ui-live-core`: registry, document validation, last-valid file state, preview history, checked save, concurrency revisions, bounded protocol and worker runtime. No GUI types.
- `rust-ui-live`: the `dev` source runner and the direct CLI client. The client uses the private local manifest rather than driving the screen.
- `rust-ui-live-hot`: optional hot-patch boundaries for UI code, including code in a library crate, with a startup check for boundaries that cannot be patched. Without its `hotpatch` feature, each boundary is a plain function. See the [guide](LIBRARY-HOTPATCH.md).
- `rust-ui-live-sample`: example schema, baseline, argument parsing, sample-state restoration and optional status output. It is not a second theme store for host apps.
- `rust-ui-live-demo`: egui mapping and native UI. Application state survives presentation changes.
- `rust-ui-live-library-demo` and `rust-ui-live-library-ui`: the `egui-library` sample, an egui shell with its drawing code in a separate library crate.
- `rust-ui-live-iced`: Iced mapping over the same core and data.

File reads, validation, persistence and socket handling run on a worker. The UI reads a short-lived snapshot and reports which revision it used. Session revisions distinguish concurrency changes from accepted content revisions.

Ordinary editor saves persist directly to the development file. Direct preview commands are temporary until save. External edits invalidate stale requests and create conflicts when a preview is pending. [Persistence limits](PROTOCOL.md) are explicit.

Rust source saves use a separate Cargo build/restart runner. It is portable: CI runs its lifecycle check on Windows, macOS and Linux. Only the opt-in hot-patching adapter is limited to Windows; it runs the external dx tool ([decision 0004](decisions/0004-ordered-live-update-fallbacks.md)). No compiler, renderer or binary hot-patch engine is reimplemented. A failed build keeps the prior process. General host state remains the host's responsibility.

The initial reuse decision is in [decision 0001](decisions/0001-small-file-driven-proof.md). Existing theme/inspection/hot-patch projects remain candidates for deeper integrations. Current implementation evidence is in [validation](validation/2026-12-03-v01.md).
