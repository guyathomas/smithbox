# script-gparam-core

`ed-gparam/src/gparam_core`: the GPARAM files of a project and its game. It registers the `Editor` for `gparam` and has no commands:
those of the lists and fields come with script-gparam-ui. Specification: map-script §1, §7 and map-script-2.

## What it exports

```rust
pub struct GparamFiles;                                    // a Part with the files that are open
files.docs(); files.doc(DocId); files.doc_of(id)           // the file that a group, field or row is or was in
list(&Project) -> &[FileEntry]                             // all files of the game and the project, open or not
open(&TaskContext, &VfsPath) -> DocId                      // stays open until the editor is unloaded
reload(&TaskContext, DocId); close(&mut Project, DocId)    // what is unsaved is lost
Reader::new(&Project)?.read(&FileEntry) -> Gparam          // without opening it, as for a search in all files
    .read_vanilla(&FileEntry) -> Option<Gparam>            // as the game has it
pending_files(&Project, Which::{Unsaved, One(DocId)})      // for sb_edit::save

GparamDoc { id, file, .. }: header(), compression(), has_time_of_day(), groups(), group(id), field(id), row(id), field_of(row), rows(field)
    group_by_key(key), field_by_key(group, key)
    slots(field, except) -> Slots                          // is_taken(id, time), next_free(start, time); also from any rows
    to_gparam(), to_param(group), to_field(field)          // copies, as sb-scripts has them: for exports
    status(id) -> VanillaStatus; vanilla()                 // groups and fields against the game's file, always current
Group { key, name, comments, fields }; Field { group, key, name, unk, value_type, rows }; ValueRow { id, time_of_day, value }
Value, ValueType (16 types: label(), default_value(), from_class(), from_file(FieldValues)); value.convert(ValueType), changed(Change, &Value)

// Edits. None: nothing to do, no step. `.described(..)` renames the step, `.added()` has the ids of what it puts in
GparamEdit::add_groups, add_fields (from annotations), add_rows, duplicate_rows(.., CopyTo), delete_groups, delete_fields, delete_rows
    set_values(rows, &Value, Change), set_ids, set_times, set_rows(Vec<(row, ValueRow)>)       // of any fields and files
    import_row(.., RowPlace), import_field, import_group, import_file, replace_rows_by_id
    insert_group, insert_field, insert_rows (at an index, as they are), set_group_texts, set_field_texts, set_header   // for a merge
    begin_merge, end_merge                                                                     // the first and last one of a merge

GparamAnnotations                                          // a Part: names, descriptions, types and enums, by language
```

Documents are `DocKey::new("gparam", path)`, histories `HistoryId { editor: "gparam", view }`. Groups, fields and rows have ids of the
project, which come back with an undo; after `reload` and `import_file` they are new. Look at a file, make an edit from it and run
it under one lock. When the file was closed or read again since, the edit is refused with `NotFound`; when what it changes was
only deleted, it runs without a visible change. Several edits as one step: `project.group(..)`, each made from what those before
it left. A dragged value: `take_back()`, make the edit, `live(..)`.

The file has a list for each group of the IDs that the game uses (`unk_param_extras`). Every edit keeps the lists right; only a
merge has more to do. Run its edits in one `project.group(..)`, with `begin_merge` as the first and `end_merge` as the last one: C#
makes the lists once for the whole merge, and a merged value for an ID that the game ignored makes the game use it.

## What differs from C#

Files and edits:
- An edit that changes nothing is no step: IDs, values and times that the rows have already.
- Files from before Sekiro never get a time of day. A value of another type than the field is an error; C# leaves it out.
- A binder without its GPARAM file is an error; C# shows an empty file. Names in binders count whatever their case. A save replaces
  the entry that was loaded and exact copies of it, not every entry with the name before the extension.
- More values in a field than the file has room for are an error at the save that names the field.
- Lists of what to change can have something twice. It counts once, and in `set_rows` the last one counts.
- A redo of Add and Multiply sets the same values again; C# calculates with what it finds.
- An unknown language for the annotations gives no names; C# crashes. An unknown type in them gives a message.

Two views of one file, each with its own undo steps:
- An undo in one view leaves the lists of IDs alone where the other view changed them; C# puts all lists back as they were. When a
  row was out of the file in the meantime, its ID may come back at the end of the list, which makes no difference to the game.
- The list of groups and the header belong to the content that they were changed in, so an undo doesn't reach into a file that
  the other view imported since.
- A redo for a row that the other view has taken back, or whose field or group it has, is refused with `NotFound` and stays in the
  list of steps. When that view had already undone and redone its step once, the redo can be accepted; it shows when the row is back.
- When both changed the same thing, an undo gives what its edit found, as in C#. The same goes for whether the game uses an ID when
  both changed rows that have it.

## Left to others

- `Actions/GparamMergeAction.cs` goes with script-gparam-merge, as it needs `Tools/Merge/GparamMerge.cs`. The edits for it are here. The
  Full Mod merge works on files that aren't open, and needs the rule for the lists (`extras.rs`) for a plain `Gparam`.
- "Copy As" in the list of files, which writes an open file under another name, also in its binder: script-gparam-ui, with
  `to_gparam()` and `compression()`. In a binder that is the compression of the entry; the binder's own comes from reading it again.
- After a save C# empties what the viewports keep of these files: `FogVolumeBank.ClearSettingsCache`, `GparamLightingBank.ClearCache`
  and `ExistingViewportEnvironment.Invalidate`. Whoever ports those watches the documents, or uses `PendingFile::on_saved`.
- The reloader (`JSON/GparamReloaderOffsets.cs`) goes with script-gparam-reloader.
- Dead code, not ported: `BatchChangeAction`, `EditEffectType`, `GparamEditorContext`, `GparamUtils.CreateDuplicateFileName`,
  `GparamConstructUtils.ParseFloats` and `ParseInts`, `SetValue`, `AddValue`, `GparamEnumOption.CompareTo`.
- Each preview that adds rows leaves a few bytes in the index of ids until its file is closed. `IdBlocks` in sb-edit can't take a block
  out again.

## For the maintainer to check

```sh
SMITHBOX_GAME_DATA=<game_data.txt> cargo test --release -p ed-gparam --test gparam_core -- --ignored --nocapture installed
```

It opens every GPARAM file of each installed game, edits it, saves it into a temporary project and reads it back. Games whose
files are compressed with Kraken need the real Oodle library.
