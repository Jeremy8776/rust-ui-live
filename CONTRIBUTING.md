# Contributing

Read [the build plan](docs/BUILD-PLAN.md) and [decision 0001](docs/decisions/0001-small-file-driven-proof.md). The first slice, a framework-independent loader and native egui sample, is complete. The Iced example, the development runner and an experimental Windows hot-patching adapter followed it. Broader reuse experiments remain open.

## Working agreements

- Keep the core independent of any GUI framework. Put conversions and lifecycle work in adapters.
- Reuse existing software where it meets the need; document why a new component is necessary.
- State capabilities precisely. Do not describe fast Rust hot-patching as zero compilation or a sample as an existing-app integration.
- Preserve dirty worktrees and concurrent work. Use an isolated branch for each work package.
- Keep changes modular, with one clear purpose per module. Prefer splitting files that grow beyond roughly 400 lines.
- Test meaningful reload, validation, persistence and state-preservation failures. Do not add tests that only mirror setters.
- Record actual toolkit versions, platform and commands with validation results.
- Do not put user documents, local machine paths, credentials or unrelated source into the repository.
- Original code uses the MIT licence. Preserve dependency licences and notices.
- Public descriptions lead with normal editor saves. Automation is an optional client of the same editing path.

## Local verification

For documentation changes, check relative links, milestone consistency and claims against linked primary sources. For implementation, target the affected package and record meaningful verification evidence.

On the originating Windows machine, run one Cargo process at a time with targeted packages and `-j 8`. Avoid workspace-wide local builds and local CI. Other machines can use their own documented resource limits.

Before publishing a package or release, agree the scope and approval separately. A completed sample does not establish support for other operating systems or framework versions.
