# Handover: event scripts (EMEVD)

Written on 2026-12-23 for an agent that knows nothing of the sessions before. The text can go into `tauri/docs` as it is.

## State

| Package | Where | State |
|---|---|---|
| script-emevd-core | `crates/ed-emevd/src/emevd_core` | Done, checked by a second agent. [Pull request 64](https://github.com/guyathomas/smithbox/pull/64), branch `claude/project-thread-nhl661` |
| script-emevd-ui | the same crate, `ui/src/editors/emevd` | Not begun. The next step |
| script-emevd-code-tools, script-emevd-merge | the same crate | Not begun |

Nothing else is on a branch or only on a machine. **There is no page yet**: a user of the program sees nothing of this.

What it does: finds the event files of a project and its game, reads them when they are needed, and decodes them with the layouts of the
game's instructions into lines, nested blocks (if, skip, goto, switch), parameters and problems. Edits with undo, comments, aliases, templates,
search, mass edit, inlining, saving. In Dark Souls II the files are in the regulation.

Read `tauri/docs/packages/script-emevd-core.md` first: all functions and commands, every intended difference from the C# app, and what is
compared with it. The C# source is `src/Smithbox.Program/Editors/EMEVD Editor/`.

## Next step: script-emevd-ui

The specification is the section with its name in `map-script-2.md`; `ui/src/bindings/ed-emevd/emevd_core.ts` has the types.

1. A page asks `emevd/files`, then `emevd/read` for the files to show, then `emevd/file` and `emevd/event`. The last one has everything for
   the nested and the flat view: lines, rows, brackets, slots, problems.
2. `docs` in an answer says which changes make it stale; `null` means any change.
3. Files, events and lines are named by an id of the project that stays when they move. Every edit takes the `view` whose undo history it is in.
4. In Rust, `EmevdEditor` (`loading.rs`) still needs `navigate` and `reveal`. Other editors already send `emevd/search/<value>`, and
   `UsedBy` answers with `emevd/select/<file>/<event ID>/<line>`.
5. `data.show(view, file)` has to be called when a view shows another file, or "save the current file" doesn't know which it is.

Later: the search, the mass edit, inlining, the templates and the map's entities are finished in Rust, but have no commands. Their pages
(script-emevd-code-tools) decide what they need. script-emevd-merge needs a function that adds a file (`EmevdBank.AddFile` in C#).

## What other packages have to know

- `UsedBy` of this crate says which lines use a param row, also through an Initialize Event. It reads all event files for that.
- No link of `sb_core::reference_helpers` leads to event scripts, so there is no `Resolver`.
- The entities of a map (`map_entities`) come from the service `OpenMaps`, so there are none until the Map Editor provides it.

## Traps

- Comments are in `.smithbox/Project/EMEVD/Comments/<file>.json`, by the place of a line in the *saved* file. They are only written together
  with the event file, or while that has no unsaved changes. The C# app gets this wrong after lines were moved.
- After an undo, the way back of a redo has to be worked out again, as another view can have changed the same lines
  (`EditEvents::apply`). The first version kept the old one, and lines that were saved were lost.
- The reference data is made with `dotnet run` in `tauri/parity-app`, generators `ScriptEmevdData` and `ScriptEmevdCore`. `EMEVD_PLAIN=1` writes
  readable texts to hunt a difference, for `ScriptEmevdCore` up to 190 MB into the fixture folder: run it again without before a commit.
- `ProjectModel::open` in a test brings in the names of all files of the game. `World::model` in `tests/emevd_core.rs` has the way around that.

## Not verified

No real game file was tried, and nothing ran on Windows. For the list "To verify by the maintainer":

- `SMITHBOX_GAME_DATA=<game_data.txt> cargo test --release -p ed-emevd --test emevd_core -- --ignored --nocapture installed` reads, edits and
  saves all event files of each installed game in a project of its own, and prints what can't be read, instructions without a layout, and events
  whose nested view wouldn't give the same lines. All event script packages rest on it.
- An event file saved here opens in the C# program, and the game runs the changed event: one each of Dark Souls Remastered, Dark Souls II
  Scholar of the First Sin (in the regulation), Elden Ring. It needs script-emevd-ui.
- Comments that the C# program wrote are shown beside the same lines, and the other way round. It needs script-emevd-ui.

Known and left as it is:

- If the editor is closed and opened again *while* a save runs, a file read at that moment can be shown as it was before the save, and the next
  save would write that. `ed-model` (`model_core/loading.rs`, `read_then`) counts the saves of a file against this; the event files don't.
- Changing tens of thousands of lines at once takes long (10 to 90 seconds for 30,000 lines), as in the C# app.
- Three functions were compared with the C# code only by reading: `wrap_defs`, `is_current` of a planned mass edit, and what is selected after
  an edit of lines.
