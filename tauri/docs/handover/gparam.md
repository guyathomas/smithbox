# Handover: GPARAM

GPARAM files describe map lighting, fog, weather and other graphics settings. Each group contains fields with rows
for an ID, a time of day and a value.

## State

| Package | Where | State |
|---|---|---|
| script-gparam-core | `crates/ed-gparam/src/gparam_core` | written, checked by other agents, in pull request 57 |
| script-gparam-ui | `crates/ed-gparam`, `ui/src/editors/gparam` | written, in pull request 107 |
| script-gparam-search-massedit | `crates/ed-gparam`, `ui/src/editors/gparam` | written, in pull request 108 |
| script-gparam-transfer | `crates/ed-gparam`, `ui/src/editors/gparam` | written, in pull request 109 |
| script-gparam-merge | `crates/ed-gparam/src/merge` | [Merge plans and editor tools](../packages/script-gparam-merge.md) |
| script-gparam-viewport | `crates/ed-gparam/src/viewport`, `crates/ed-map/src/scene/gparam`, `ui/src/editors/gparam/viewport` | [Map preview and lighting](../packages/script-gparam-viewport.md) |
| script-gparam-reloader | `crates/ed-gparam` | Windows live reload remains unavailable |

There is no unfinished branch. Read `docs/packages/script-gparam-core.md` for the files and edits and
`docs/packages/script-gparam-ui.md` for the page and its commands first; the tools have files of their own there. The C# original is
`src/Smithbox.Program/Editors/Gparam Editor/`, and `docs/map-script-2.md` says which folder belongs to which package.

## What other packages have to know

- **script-gparam-merge** also takes over `Actions/GparamMergeAction.cs`, which `map-script-2.md` counts to the backend: it needs
  `Tools/Merge/GparamMerge.cs`. A merge is one `project.group(..)` of `insert_*` and `set_*` edits between
  `GparamEdit::begin_merge` and `GparamEdit::end_merge`. Without those two the game ignores some merged values. The Full Mod merge
  works on files that aren't open and needs the same rule (`gparam_core/extras.rs`) for a plain `Gparam`.
- **Viewport lighting** uses unsaved documents in the GPARAM Editor. Saving, copying, deleting or merging files
  calls `ed_map::scene::rendering::invalidate` to refresh the other views. The next worker request rebuilds the lighting bank.
- **script-gparam-reloader** has `JSON/GparamReloaderOffsets.cs`, which isn't ported.

## Traps

- A file lists for each group the IDs that the game uses (`unk_param_extras`). A value whose ID isn't listed is ignored, and files of
  Dark Souls III and Sekiro have many of those. Never change rows other than with a `GparamEdit`: it keeps the lists right.
- Two views of one file have undo steps of their own. The code for that is `changes.rs`, `extras.rs` and `Objects` in `doc.rs`. Every
  fault found in the checks was there; run all of `tests/gparam_core.rs` after a change. The fixes from the last check (commit
  `170ca5db`) have tests, but no other agent has looked at them.
- The reference data comes from the C# classes: `parity-app/Generators/ScriptGparamCore.cs`. For a larger comparison raise the number
  of seeds there for a moment, and put the fixtures back afterwards.
- Bloodborne can have both `x.gparam` and `x.gparambnd`. Keep the selected document ID in the preview cache key
  so changing between these files updates the light.
- In `ed-param/src/bank/loading.rs` and `ed-text/src/text_core/loading.rs`, `load` reads the files and then puts them in place if
  no save runs at that moment. A save that begins and ends while it reads goes unnoticed, and the old content would be shown as
  saved. Found by reading, not by a test, and not fixed. `gparam_core/files.rs` and `ed-model` (`model_core/loading.rs`,
  `read_then`) count the saves of each file and read it again.

## Not verified

No real game file and no real Oodle library was tried. For the maintainer:

- `SMITHBOX_GAME_DATA=<game_data.txt> cargo test --release -p ed-gparam --test gparam_core -- --ignored --nocapture installed`
  (in `tauri/`) opens, edits and saves every GPARAM file of each installed game in a project of its own; the games aren't changed.
  Needs real game files, and the real Oodle library for those with Kraken. Every later GPARAM package rests on it.
- A project whose GPARAM files were saved here opens in the C# program, and the game shows the change: one each of Bloodborne
  (`gparambnd`), Dark Souls II (`.fltparam`), and Sekiro or Elden Ring.
- Compare the GPARAM Editor in Game mode against the Map Editor on a real map at the same time and weather.
  Edit a light, undo it, then save a second edit and check the other view refreshes.
