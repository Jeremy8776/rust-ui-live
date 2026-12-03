# Decision 0003: withdraw the design workbench

3 December 2026. Status: withdrawn at Jeremy's request. Superseded by [the live development direction](../LIVE-WORKFLOW.md).

The earlier experiment added a separate component draft, a design registry and a `promote` command that copied functions into application source and created local commits. That workflow does not meet the product goal: edit the real Rust UI in its existing location and see the running application change.

The workbench, function splicer, promote command and sample-only component library have been removed. The sample component lives in the egui binary crate again and is called through the existing hot-patch boundary. Existing code hot-patching, ordinary presentation-file reloads, frame capture and the build/restart runner remain.

The original experiment remains in Git history and in the preserved local design branch. Its timings are historical evidence, not qualification of the current source. In particular, keeping a draft inside a tiny binary did not establish live updates to real application library crates.

No separate visual editor, draft-to-production step or automatic source promotion is planned. Review [decision 0002](0002-code-hotpatch-and-frame-verification.md) for the retained experimental backend and its limits.
