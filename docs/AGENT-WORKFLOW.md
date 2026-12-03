# Agent-driven live UI editing

Primary user requirement, 3 December 2026: command an agent to change an interface and see the changes happen almost in real time.

Status: proposed workflow. No bridge, live agent session or timing result exists yet.

## The experience to prove

1. Keep a development build of the real application open.
2. Tell the existing agent: "Make the sidebar narrower, add more space between the settings rows and lighten the background."
3. The agent reads the exposed properties and current revision, then applies one validated batch.
4. The running app redraws using its actual widgets, preserving text input, scroll position and application state.
5. The agent checks the rendered result and reports any unsupported part of the request.
6. Continue with "a little wider", "undo that last change" or "save this version" without rebuilding for supported presentation edits.

The value is the short conversation-to-visible-result loop. A large visual editor and broad framework coverage should not delay that proof.

## Manual edits use the same workflow

Manual editing in a normal code editor is a first-class requirement alongside agent commands. The reload mechanism must respond to the saved content, regardless of who changed it. An agent connection must not be required for a manual file edit to appear.

| Edited content, manually or by an agent | Planned update path |
| --- | --- |
| Supported presentation values in an external file | Validate and reload into the running app without a Rust compile |
| Rust UI code in a `.rs` file | Compile changed code and hot-patch where a compatible backend supports it; otherwise rebuild/restart with an explicit status |
| Rust types, dependencies or other changes beyond the backend's capabilities | Rebuild as required; do not promise state-preserving hot-patching |

Saving Rust code is not equivalent to editing runtime presentation data. WP0 must evaluate a real manual Rust UI edit, including the target app's separate UI crate, before claiming that code-edit path works. Its compile/update latency is measured separately from the presentation-file target.

The first egui and Iced proofs must alternate manual presentation-file edits and agent edits, and show that each sees the latest values. Later revision checks and save-conflict handling must prevent an agent's stale edit or undo from overwriting intervening manual work. Tool-managed undo is separate from the user's code editor undo history.

## First proof uses existing agent capabilities

In M1, an existing coding agent can read a documented property registry and edit a small presentation file using its normal file tools. The app validates and reloads the data. Use upstream egui inspection where suitable to obtain a tree, screenshots or input feedback. Those facilities do not themselves expose arbitrary layout property editing. [egui inspection documentation](https://github.com/emilk/egui/blob/main/crates/egui_inspection/README.md)

The file-driven proof writes the development configuration to disk. Treat those edits as persisted development changes, with an explicit saved checkpoint or diff for reversal. Do not describe them as temporary runtime previews. M3 adds separate preview/apply/save semantics through the agent control layer.

This project need not host a model, build another chat application or choose the user's provider. Any agent able to edit the file can participate in the first proof. A later MCP facade is one candidate for structured access across compatible clients, not a dependency of M1 or a claim of current compatibility.

## Later structured controls

M3 should expose a small typed interface, reusing existing protocols where practical. The following are proposed responsibilities, not implemented tool names:

| Responsibility | Required behaviour |
| --- | --- |
| Discover | List editable property IDs, types, units, bounds and adapter capabilities |
| Inspect | Read current values, accepted revision and available observation evidence |
| Preview | Validate and apply a batch against the expected revision, returning rejection details if necessary |
| Verify | Distinguish accepted values from a rendered result; obtain frame evidence where supported |
| Revert or undo | Reverse the last edit batch without resetting unrelated application state |
| Save | Persist accepted changes with external-change detection and a reproducible normal launch |

Updates must be atomic at the batch level. If the expected revision is stale, reject the update and return the current revision so the agent can inspect again. If a targeted property is unsupported, reject the batch for that app rather than silently applying only part of a request. Report when Rust source work and a build are required.

Reusing an accessibility tree does not supply a complete editable UI model. Application registration must connect meaningful component/property IDs to the actual values the UI reads. Existing custom widgets or drawing require their own exposed properties.

## Meaning of almost real time

Measure two different intervals:

- **Prompt to visible result:** includes the agent understanding the request, inspecting the app, choosing edits and sending them. Record the actual duration; this project cannot guarantee model response speed.
- **Valid edit to visible frame:** the application-side reload or preview delay. The initial target remains p95 below 250 ms over 30 warm edits on a named machine. This is unmeasured until the proof runs.

The app should display each completed valid edit batch promptly. Do not try to render incomplete streamed JSON or imply that arbitrary Rust-code changes bypass compilation. Existing hot-patching tools can assist code changes, subject to their integration limits. [Subsecond documentation](https://docs.rs/subsecond/0.7.10/subsecond/)

## Acceptance session

Record one real agent session with three successive instructions: an initial multi-property change, a relative refinement and an undo. Use the visible application as the evidence source. Record accepted revisions, same process ID, preserved app state and absence of Rust compiler invocations for supported data edits.

Include an invalid or unsupported edit and a stale-revision test when the structured interface exists. Neither may partially change the app. Verify saved values after a fresh launch. Report observation limitations explicitly, such as a screenshot failing, instead of claiming the agent saw a result it did not observe.

Start with egui. Prove the shared contract in Iced next. Defer an optional manual visual editor until the agent workflow is useful on its own.
