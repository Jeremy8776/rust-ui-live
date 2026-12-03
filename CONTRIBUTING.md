# Contributing

The repository currently contains a roadmap and design documents. Read [the build plan](docs/BUILD-PLAN.md) and complete M0 before introducing implementation or dependencies.

## Working agreements

- Keep the core independent of any GUI framework. Put conversions and lifecycle work in adapters.
- Reuse existing software where it meets the need; document why a new component is necessary.
- State capabilities precisely. Do not describe fast Rust hot-patching as zero compilation or a sample as an existing-app integration.
- Preserve dirty worktrees and concurrent work. Use an isolated branch for each work package.
- Keep changes modular, with one clear purpose per module. Prefer splitting files that grow beyond roughly 400 lines.
- Test meaningful reload, validation, persistence and state-preservation failures. Do not add tests that only mirror setters.
- Record actual toolkit versions, platform and commands with validation results.
- Do not put user documents, local machine paths, credentials or unrelated source into the repository.
- Select and record a code licence before accepting code contributions or publishing packages. Public visibility alone does not grant an open-source licence.

## Local verification

For documentation changes, check relative links, milestone consistency and claims against linked primary sources. There is no Cargo project to test yet.

On the originating Windows machine, run one Cargo process at a time with targeted packages and `-j 8`. Avoid workspace-wide local builds and local CI. Other machines can use their own documented resource limits.

Before publishing a package or release, agree the scope and approval separately. A completed sample does not establish support for other operating systems or framework versions.
