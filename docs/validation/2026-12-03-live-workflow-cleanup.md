# Live workflow cleanup validation

3 December 2026, Windows x64, Rust/Cargo 1.98.1, Dioxus CLI 0.7.11. Local branch `cleanup/live-development`, based on `cdc369ca318a24599462d6fa352d8889975b3e3f`. Changes are uncommitted.

## Move check

The primary checkout is now the project root; the preserved linked design checkout is `.worktrees/design-workbench`. Git worktree repair succeeded. The main transfer moved 17,965 files (5.468 GiB); the linked transfer moved 20,571 files (4.167 GiB), with no file-copy failures. Windows retained the old linked checkout's empty directory because another process held it open. The old main directory is gone.

The pre-existing launcher trial change remains 71 added lines and one removed line. Both branches and their Git history remain available. Local tools, prior observations and caches were retained; earlier binaries/session records can contain old paths and should be rebuilt/replaced with fresh sessions.

## Targeted automated checks

- CLI tests: 1 passed, including source-save/removal detection and ignoring archived worktree edits.
- egui tests: 2 passed, covering the restored card and sample state through live edits/invalid saves.
- CLI and frame-check example built with the locked dependency graph.
- The rebuilt CLI help no longer lists `promote`; invoking it returns usage failure (exit 2).
- Warnings-denied Clippy passed for all CLI targets and for all egui targets with `hotpatch` enabled.
- Changed Rust files passed rustfmt checks; the Git diff passed whitespace checks.
- The lockfile and CI configuration no longer reference either removed example package.

All local Cargo operations were targeted, sequential and used eight jobs. No workspace-wide build or local CI was run. Iced code was unchanged; its native GUI was not requalified during this cleanup.

## Real native hot-patch check

A fresh isolated session launched from the relocated checkout. Two temporary source edits changed captured pixels while retaining the same app PID (63140):

| Source | Save to captured frame | Changed pixels | Process |
| --- | --- | --- | --- |
| egui `main.rs`, label edit | 1,193 ms | 71 | Same |
| egui `cards.rs`, card label edit | 1,136 ms | 2,785 | Same |

These are two smoke observations, not a benchmark or general latency guarantee. The app read back pixels from its rendered frame; this is not physical-display latency. The fresh session's initial build took 18.64 seconds with the transferred cache.

Both source files were restored byte for byte, and restoration patches were observed. The test app accepted Close and the owned dx supervisor was stopped. Session tokens and raw runtime files remain under ignored `.local/cleanup-validation` and are excluded from this report.

## Remaining limits

Type-layout edits, Windows stack-probe failures and library-crate hot-patching were not requalified. The known failures remain in the review and roadmap. No claim of safe arbitrary Rust patching, universal toolkit support, release qualification or installed-app adoption is made.
