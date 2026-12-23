# Handover: GPARAM

Written on 2026-12-23 for an agent that knows nothing of the sessions before. GPARAM files hold a map's light, fog, weather and
the like: groups of fields, each with rows of an ID, a time of day and a value.

## State

| Package | Where | State |
|---|---|---|
| script-gparam-core | `crates/ed-gparam/src/gparam_core` | written, checked by other agents, in pull request 57 |
| script-gparam-ui | `crates/ed-gparam`, `ui/src/editors/gparam` | not started, the next one |
| script-gparam-search-massedit, script-gparam-transfer | `crates/ed-gparam` | not started, after the UI |
| script-gparam-merge, script-gparam-reloader | `crates/ed-gparam` | not started (wave 6) |
| script-gparam-viewport | `crates/ed-map` | not started (wave 5) |

There is no unfinished branch. The backend has no commands and no page yet, so the program shows nothing of it. What it exports and
how to use it is in `docs/packages/script-gparam-core.md`; read that first. The C# original is
`src/Smithbox.Program/Editors/Gparam Editor/`, and `docs/map-script-2.md` says which folder belongs to which package.

## Next step

script-gparam-ui: the commands and the lists of files, groups, fields and values. The edits are all there (`GparamEdit::..`), each
as one step of undo. A dragged value is `take_back()`, make the edit, `live(..)`. `ed-param` is the example for the page and the
commands.

## What other packages have to know

- **script-gparam-merge** also takes over `Actions/GparamMergeAction.cs`, which `map-script-2.md` counts to the backend: it needs
  `Tools/Merge/GparamMerge.cs`. A merge is one `project.group(..)` of `insert_*` and `set_*` edits that begins with
  `doc.lists_before()` and ends with `GparamEdit::rebuild_lists`. Without that end the game ignores some merged values. The Full Mod
  merge works on files that aren't open and needs the same rule (`gparam_core/extras.rs`) for a plain `Gparam`.
- **script-gparam-viewport, map-lighting, renderer-rendering-tool**: after a save of a GPARAM file, C# empties three caches
  (`FogVolumeBank.ClearSettingsCache`, `GparamLightingBank.ClearCache`, `ExistingViewportEnvironment.Invalidate`). Nothing here does
  that. Watch the documents, or use `PendingFile::on_saved`.
- **script-gparam-reloader** has `JSON/GparamReloaderOffsets.cs`, which isn't ported.

## Traps

- A file lists for each group the IDs that the game uses (`unk_param_extras`). A value whose ID isn't listed is ignored, and files of
  Dark Souls III and Sekiro have many of those. Never change rows other than with a `GparamEdit`: it keeps the lists right.
- Two views of one file have undo steps of their own. The code for that is `changes.rs`, `extras.rs` and `Objects` in `doc.rs`. Every
  fault found in the checks was there; run all of `tests/gparam_core.rs` after a change.
- The reference data comes from the C# classes: `parity-app/Generators/ScriptGparamCore.cs`. For a larger comparison raise the number
  of seeds there for a moment, and put the fixtures back afterwards.
- Bloodborne has `x.gparam` and `x.gparambnd` with the same name in its list.
- In `ed-param/src/bank/loading.rs` and `ed-text/src/text_core/loading.rs`, `load` reads the files and then puts them in place if no save
  runs at that moment. A save that begins and ends while it reads goes unnoticed, and the old content would be shown as saved. Found by
  reading, not by a test. `reload` in `gparam_core/files.rs` counts the writes of a file to notice it.
- `open` in `gparam_core/files.rs` has a last gap of that kind: when another task opens, edits, saves and closes the same file while it
  reads. `ed-model` (`model_core/loading.rs`, `read_then`) shows how to close it.

## Not verified

No real game file and no real Oodle library was tried. For the maintainer:

- `SMITHBOX_GAME_DATA=<game_data.txt> cargo test --release -p ed-gparam --test gparam_core -- --ignored --nocapture installed`
  (in `tauri/`) opens, edits and saves every GPARAM file of each installed game in a project of its own; the games aren't changed.
  Needs real game files, and the real Oodle library for those with Kraken. Every later GPARAM package rests on it.
- A project whose GPARAM files were saved here opens in the C# program, and the game shows the change: one each of Bloodborne
  (`gparambnd`), Dark Souls II (`.fltparam`), and Sekiro or Elden Ring. Can wait for script-gparam-ui, which makes such edits easy.
