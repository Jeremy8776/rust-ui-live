# Rust UI Live working instructions

This is an independent project, not a copy of ArtCraft. Read README.md, ROADMAP.md, docs/BUILD-PLAN.md and docs/EXISTING-TOOLS.md before making implementation decisions.

- Current state is planning only. Do not imply that the proposed editor or adapters already exist.
- Complete the M0 reuse decision before creating a runtime or selecting dependencies. Existing tools are genuine candidates, not a box to tick.
- Keep shared data and runtime logic free of toolkit-specific types. Require a real second-framework example before claiming cross-framework implementation support.
- Compile-free edits apply only to data the application consumes at runtime. Rust-code hot-patching still compiles code.
- Preserve the host's real components and business logic. Expose properties explicitly; do not infer arbitrary source rewriting or a new widget language.
- Keep real user documents and actions out of preview fixtures.
- Recheck Git status, HEAD, branch and other active work before editing. Never overwrite unrelated work.
- Use concise UK English and no em dashes. Distinguish proposed, implemented, compiled, tested and released.
- On the originating Windows machine, one targeted Cargo process at a time with `-j 8`; no workspace-wide builds or local CI.
- Licence selection precedes code contributions and crate publication. Do not invent an implicit licence grant.
- Do not publish packages, install into existing apps or alter other repositories merely because this roadmap mentions them.
