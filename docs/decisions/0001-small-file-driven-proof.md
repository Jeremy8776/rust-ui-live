# Decision 0001: a small file-driven proof

3 December 2026. Accepted for the first development slice, not a claim that all M0 evaluations are complete.

## Decision

Build a small generic property loader and one native egui example. Use ordinary editor saves as the primary workflow. The same files and property description are available to any compatible development tool. Public wording is about live UI development, without making automation the product identity.

The user has authorised starting a modest v1 while respecting usage and machine limits. Complete the source-based reuse decision now; retain practical Rust-code hot-patching and broader framework evaluation as explicit outstanding work. This narrows the original all-tools-before-any-code gate to a bounded proof.

## Reuse choices

- **egui/eframe 0.36.2:** already cached locally, in the launcher's 0.36 version family. Reuse its real widgets and renderer. Select OpenGL and bundled fonts; omit wgpu and inspection dependencies from the first build to limit compilation.
- **serde 1.0.229 and serde_json 1.0.154:** cached parsers and data types. The new code validates a small registered-property envelope, not a competing cross-framework theme model.
- **native-theme:** remains a candidate for a future full theme adapter. The reviewed connector requirements and broader property model are beyond this four-to-six-property proof. Do not copy its data model or promise compatibility before testing it.
- **egui-thematic:** the reviewed version targets egui 0.33 and is an in-app theme editor. Adding or porting that editor does not remove the need for file loading and application-specific layout properties here. Defer a manual visual editor.
- **egui inspection:** reuse later if richer observation needs justify its dependencies. The first checks use an optional local status file and a CPU-only layout test. No computer use or screen-driving dependency is introduced.
- **Subsecond/hot-lib-reloader:** keep as code-reload candidates. Do not install a compiler runner or rearrange ArtCraft's workspace during this small slice. Manual `.rs` hot-patching remains untested and is not part of this proof's completion claim.

Sources and documented limits are in [the existing-tools review](../EXISTING-TOOLS.md). These are source/API and local-cache assessments, not runtime comparisons between the alternatives.

## Licence and resources

Use MIT for new original project code, following the standard [MIT text](https://opensource.org/license/mit). Dependencies retain their own licences. No third-party implementation is copied.

Use one targeted Cargo process at a time with `-j 8`, start offline with cached crates, and keep this project's target directory separate from active ArtCraft builds. The example polls one bounded local settings file every 100 ms in a worker thread. No model calls, downloads of model weights, new chat application or resident service are needed.

## Completion evidence

Require focused loader tests, a compiled native example, a CPU-only UI-layout/state test and a native edit/recovery check through direct status. Report app-generated layout evidence separately from pixel-level visual testing. Defer the 30-edit frame benchmark, Iced support, source hot-patching and packaging rather than treating a small sample as a finished cross-framework product.
