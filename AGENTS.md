# Rust UI Live working instructions

This is an independent project, not a copy of ArtCraft. Read README.md, ROADMAP.md, docs/BUILD-PLAN.md and docs/EXISTING-TOOLS.md before making implementation decisions.

- The core, direct CLI, native egui/Iced examples and Windows source runner work. Read docs/validation/2026-12-03-v01.md and distinguish app-reported view/layout evidence from physical rendering qualification.
- Read docs/decisions/0001-small-file-driven-proof.md for the accepted bounded reuse decision. Remaining M0 experiments stay open.
- Public wording leads with live UI development and ordinary editor saves. Automation is an optional compatible client, not the product identity.
- Hot-patch boundaries need a public symbol on Windows. Use `rust-ui-live-hot` (docs/LIBRARY-HOTPATCH.md) and prove a patch by pixel diff, never by a `Hot-patching` log line.
- Keep shared data and runtime logic free of toolkit-specific types. Require a real second-framework example before claiming cross-framework implementation support.
- Compile-free edits apply only to data the application consumes at runtime. Rust-code hot-patching still compiles code.
- Preserve the host's real components and business logic. Expose properties explicitly; do not infer arbitrary source rewriting or a new widget language.
- Keep real user documents and actions out of preview fixtures.
- Recheck Git status, HEAD, branch and other active work before editing. Never overwrite unrelated work.
- Use concise UK English and no em dashes. Distinguish proposed, implemented, compiled, tested and released.
- On the originating Windows machine, one targeted Cargo process at a time with `-j 8`; no workspace-wide builds or local CI.
- New original code uses the repository's MIT licence. Preserve dependency licences and notices.
- Do not publish packages, install into existing apps or alter other repositories merely because this roadmap mentions them.
