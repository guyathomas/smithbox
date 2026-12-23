# script-emevd-core

`ed-emevd/src/emevd_core`: the event scripts of a project and its game. It registers the `Editor` for `emevd`, the service `UsedBy`
and the commands `emevd/*`. Specification: map-script-2, "script-emevd-core".

## What it exports

What an event means, without a project (`Layouts` is the game's catalog and the file's strings):

```rust
Script::new(layouts, &Event)                          // .lines: kind, args, params, skip and goto targets; .spans, .slots
decompile(&script) -> Vec<Node>; compile(&script, &nodes); rows(..); flat_rows(..); structured_lines(..)
check(..) -> Vec<Problem>; check_own_flags; flag_target; map_parts; own_flag; has_flow; Flow
TreeEdit; Unit; Place; Patch; EditResult; Refusal; ClipLine; copy; find; unit_of; place_of      // plans of a changed structure
search(..) -> Vec<Hit>; Query; plan(..) -> Vec<PlannedChange>; MassQuery; MassChange            // global search, mass edit
inline(..); uses(..); slot_uses(..); is_passed(..); same_event; same_body; same_properties; copy_event; next_free_id; call_lines
```

The files of a project:

```rust
pub struct EmevdData { pub catalog, .. }              // a Part
data.files() -> &[EventFile]; data.file(id); data.file_named(name); data.is_shared(&file); data.resolve(&from, event ID)
data.find(uid) -> Result<At { file, content, event, line }>                                     // of an event or a line
data.script(&content, &event); data.layouts(&content)
EventFile { id, name, path, .. }; .read() -> Result<&Content>; .content(); .problem(); .doc(); .status(&files); .in_project(); .is_common()
Content { doc, .. }; .events() -> &[EventDoc]; .with_id(i64); .statuses(); .status(&event); .vanilla_of(&event); .comment(uid); .head()
EventDoc { uid, .. }; .event() -> &Event; .lines() -> &[u32]
read_files(&TaskContext, &[id]); read_file; load; unload; pending_files(&Project, SaveScope)

// Any change of any files, as one step. `None`: nothing to do
EventEdit::new(&Project)?; .set_args; .set_parameter; .set_id; .set_rest_behavior; .set_lines(event, Vec<LineSource>, parameters)
    .restructure(event, &EditResult); .insert_event; .remove_event; .set_events(file, Vec<EventSource>); .select(after, before); .finish(name)
EditEvents: Action; .shown_in(view); .described(..); .touched(); .selected()
edits::{delete_lines, duplicate_lines, step_lines, move_lines, insert_lines, wrap_lines, wrap_defs, copy_lines, set_args, set_slot, new_slot,
        check_id, suggested_id, add_event, duplicate_event, delete_event, calls_to, set_event_id, set_rest_behavior}   // what the user does

set_comment(&TaskContext, uid, text); set_alias(&TaskContext, file or uid, text); file_alias; event_alias; event_name
load_templates; save_template; archive_template; EmevdTemplate
map_entities(&TaskContext, map) -> Option<Vec<MapEntity>>                                       // of the map that is open in the Map Editor
link_to(file, event ID, line) -> "emevd/select/<file>/<event ID>/<line>"
```

Documents are `DocKey::new("emevd", "<path>")`, one for each file that was read; histories `HistoryId { editor: "emevd", view }`.
Files, events and lines have ids of the project (`uid`), which stay when something is moved or gets another ID. An undo brings the old ones
back. It never fails for what another view did: what was taken out is kept until the file is closed, and is changed there.

Commands: queries `emevd/files`, `file`, `event`, `catalog`, `lines/copy`, `event/suggest-id`, `event/check-id`, `event/calls`; edits
`emevd/args/set`, `slot/set`, `lines/{insert,delete,duplicate,step,move,wrap}`, `event/{add,duplicate,delete,set-id,set-rest}`; tasks
`emevd/read`, `comment/set`, `alias/set`.

Links: no `Link` of `sb_core::reference_helpers` leads to event scripts, so there is no `Resolver`. `UsedBy` answers which lines have a param
row, also through an Initialize Event. The commands of its answers are for script-emevd-ui: `emevd/select/<file>[/<event ID>[/<line>]]`.

Speed (release, 4 cores, 400 made-up files with 100 events of 60 lines, `common_func` with 2000): load 25 ms, read all files 100 ms, who uses a
param row 240 ms, an event for a page 0.8 ms, a change below 0.5 ms. Without Kraken.

## What differs from C#

- **Comments move with their lines** in the file, too. C# writes them only when a comment was changed: after lines were moved or deleted, they
  belong to other lines.
- **An undo never fails** because another view deleted what it changes.
- **Events with the same ID** are compared in pairs. C# compares all of them with the first one of the game.
- The state of an event is known at once. When the game's copy of the file can't be read, its events are `NoVanilla` (C#: `Added`).
- After a save an event file in the regulation (Dark Souls II) is compared with the game's again. C# calls it `Modified`.
- An event file that has left the regulation since it was loaded is warned about and stays unsaved.
- A file that couldn't be read is tried again. C# leaves it empty until the project is opened again.
- A value that doesn't fit its argument is refused with a message. C# ignores it.
- The warning about calls of a deleted event leaves out the calls inside it.
- The byte order of the console version (`DarkSouls1BE`) counts when arguments are read and written.
- Nesting stops at 200 levels; what is deeper is shown flat. A parameter that points past the last line is dropped by a change of the structure.
- Regions of old games, which have no kinds, are `Region` in the list of entities (C#: `MSB1: Region`).
- Templates that are taken away go to `.backup`, as every file that this program replaces.
- Paths inside the regulation have a slash in front in messages.
- **Undoing a step that was done again** brings back what another view did in between. C# restores what was there before the first time, and
  the file can count as saved then without being as on the disk.
- A comments file that couldn't be read, or that another program changed since, is kept as `.bak` when comments are written over it.
- An argument can't be infinite or no number. An undo selects what it changed, also after Change ID.
- Inlining a call with a parameter of negative or huge size gives no answer; C# throws (`EmevdInline.cs:52`). Parameters of lines past 2^32
  don't move to the first lines (`EmevdStructureEdit.cs:499`).

## What is compared with C#

- `emevd_core.rs` with `ScriptEmevdData`: small projects of all 11 games with what C# finds, reads, edits, comments and saves there.
- `emevd_logic.rs` with `ScriptEmevdCore`: 599 made-up events with everything that C# makes of them, 5360 random edits with their result or
  refusal, 31,000 answers on the control flow. Larger runs that aren't committed had 240,000 events and 2.1 million edits.
- Not compared: `wrap_defs`, the selection after an edit of lines, `is_current` of a planned mass edit.
- Changing tens of thousands of lines at once takes long, as in C#: 10 s to delete 30,000 of 60,000 lines, up to 90 s to duplicate them.

## Left to the others

- script-emevd-ui: views, selection, filters, collapsed blocks, the clipboard. `EmevdEditor::reveal` and `navigate` belong into `loading.rs`,
  with the verbs `emevd/select/…` and `emevd/search/<value>`, which other editors already use. `data.show(view, file)` says what
  `SaveScope::Current` saves. `emevd/files` has no `docs`, as reading a file opens a document.
- script-emevd-code-tools: `search`, `plan`, `inline`, the templates and `map_entities` have no commands yet, as their pages decide what they show.
- script-emevd-merge: adding a file (`EmevdBank.AddFile`) and reading the regulation of another project.

## For the maintainer to check

1. `SMITHBOX_GAME_DATA=<game_data.txt> cargo test --release -p ed-emevd --test emevd_core -- --ignored --nocapture installed`: reads, edits and
   saves all event files of each installed game in a project of its own. It prints the times, what can't be read, instructions without a layout,
   and events whose nested view wouldn't give the same lines.
2. An event file saved here opens in the C# program, and the game runs the changed event: one each of DS1R, DS2S (in the regulation), ER.
3. Comments that C# wrote are shown here beside the same lines, and the other way round.
