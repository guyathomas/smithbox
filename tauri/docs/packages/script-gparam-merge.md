# GPARAM merge

`ed-gparam/src/merge` compares GPARAM, FLTPARAM and GPARAM binders from projects, mod folders, loose files and Data Transfer exports. The reference is `Editors/Gparam Editor/Tools/Merge`.

- Groups and fields match by key and occurrence. A value is all the keyframes of an ID, in order. The tool combines edits to separate IDs and checks the affected entry again on apply. It preserves the target's file version.
- A partial transfer overlays the exported groups, fields or IDs and cannot remove unexported content. The source file and keys are used where possible, with the selection as a fallback.
- The ordinary apply task opens affected files and groups the choices into one undo step, using the existing merge actions to rebuild the lists of IDs that the game reads. Adding files that have no target is a separate, confirmed copy of stored bytes. That operation writes immediately and refuses existing paths.
- The full mod service reuses the same comparison and edit operations on an isolated in-memory document. It keeps removals out of the result and calls the supplied resolver for each conflict.

## Shared code for editors

`sb_core::merge::editor` registers the commands and list for a `Driver`. Its `analyse` supplies the files, each with differences and a snapshot. `prepare` opens targets before `apply` takes the exclusive lock. Stale worker results and superseded plans are refused. `select` navigates to the target. A driver can also provide per-file options, copy destinations or new IDs. Sources in `sb_core::merge::source` are always read through the project-only filesystem, except an explicitly selected loose file. The UI builds on `$lib/merge/MergePanel.svelte`.

## Verification

Run `cargo test -p ed-gparam --test merge` and, in `ui`, `pnpm exec vitest run src/editors/gparam/merge src/editors/text/tools/merge.test.ts`. Tests use synthetic files and the actual project, action and transfer code. The merge itself has not been compared against a live C# session.
