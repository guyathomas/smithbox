# Param patch and regulation merge

An exported regulation starts from the original game file. Smithbox compares its decoded header and
ordered members with what the Param Editor loaded. A new version number is unnecessary for a change
to invalidate a review. This also protects unknown entries that the editor carries through unchanged.
If the game files changed, reload the project and review the merge again. Saving the same contents
with a different outer encoding still works. A delta patch can be exported independently.

The input list for regulation export includes the files used by the original game and each
participating project. This covers system, graphics and event binders as well as the loose
Dark Souls III gameparam binder. A first loose save is protected immediately, before reopening
the project. For project inputs the merger keeps the name of the selected regulation before
loading the other files and checks the files found in the loaded bank. When a game
archive provides a file, both the header and the data file are protected. The review
and the final write check the current project paths again. This includes a first loose
save after analysis. An export built from delta patches also protects the game's binders.

The Param Editor's merge panel analyses two or more delta patches, or regulations from projects and files. The current project's unsaved edits can take the first place in a direct merge. A source project is read from disk. The source order and output path are shared with C#.

The Rust implementation is in `ed-param/src/merge`. Its references are `ParamDeltaAutoMerge.cs`, `ParamRegulationAutoMerge.cs`, the delta patcher and the regulation upgrader.

- The unit of comparison is a field of an ID and occurrence, or an entire group for table params. Exports of all rows are reduced against vanilla. Legacy table positions are converted using the game's order.
- Matching values share one choice. The earliest and latest strategies follow source order, including repeated agreement with an earlier value. A deletion overrides the individual field choices, which remain available if the row is kept again. Manual field values use the PARAMDEF.
- Direct files are supported for DS3, ER, NR and AC6. Older regulations can be upgraded in memory in ER, NR and AC6 if the necessary diffs exist. Other games can use project banks and deltas.
- The result can be imported in one undo step, saved as a delta or used to rebuild the game's regulation. Export preserves unedited entries. It refuses incompatible versions, missing target params, the game's regulation and all input names, even if a source has moved. This also protects delta patch inputs.
- Both exports review the destination before saving. Existing files require confirmation for that particular file and merge plan. Changing a resolution or strategy invalidates the review. Before publishing, the writer rechecks the project, merge, destination folder and file. A new output cannot replace a file created by another writer. A conflict requires a fresh review.
- If a kept row is missing from the project, import restores the matching game row by ID and occurrence before applying its changed fields. This also restores a row kept against a deletion when every field matches the game. A merge into an empty param needs a known row layout. Ordinary conditional delta imports keep their existing behavior.
- The patch list shows the source version and flags mismatches. Patches for other games appear only when the delta import setting for all entries is on. The existing compatibility checks still apply during analysis.
- Whole-mod merging is a separate package, `param-merge-full-mod`.

## Verification

Run `cargo test -p ed-param --test merge --test delta_patcher --test upgrader --test param_bank`, `cargo test -p sb-settings --test settings`, and in `ui`, `pnpm exec vitest run src/editors/param/merge`. These cover the engine, source ordering, resolution, upgrade, export, reload, undo, stale plans, competing writers and panel interactions. The integration tests reuse the delta and upgrader fixtures. A live game installation and an independent C# run of the merge itself have yet to be checked.
