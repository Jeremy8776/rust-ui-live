# Live editing workflow

Keep the real app running, edit supported presentation values and save. Normal editors and compatible tools use the same path.

For temporary experiments, inspect the app through the CLI, preview one or more values against its current revision, refine or undo, then explicitly save or revert. There is no dependency on screen automation or a particular authoring client.

The native examples expose colours, spacing, font size, sidebar width and visibility, heading text and isolated sample content fixtures. Invalid or incomplete file saves keep the previous valid values. The window and direct status show diagnostics.

Presentation edits stay in the same process. Rust-source edits compile and restart through the Windows source runner; failed builds keep the old preview. The sample state restore option preserves example input, not arbitrary application documents.

[Direct protocol](PROTOCOL.md) | [Integration](INTEGRATION.md) | [Validation](validation/2026-12-03-v01.md)
