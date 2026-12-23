# Port: fx-core

What the agent that wrote it reported. This is package `visual-fx-core`: the FX Editor's bank of effects.

## Crate

ed-fx (module core). It is new, with the line in the workspace, in `headless` and in `headless::register`.

## Ported

- FxBank.cs: finding the effects of all eleven games in the binders with their versions, the game's copy to compare with, aliases, loading, reload, saving, deleted effects, free ids, stems, the names of files in binders, the effect tables of Dark Souls II, what is unsaved
- FxBank.IndexBinder.cs: a binder that comes to the project later (`index_binder`)
- FxBank.Resources.cs: the indexes of textures, models and animations, the binder that has the resources of an effect, names and ids of new ones, samples of the game's files, imports that wait for a save
- FxBinderIndex.cs: what a file in a binder is (`binders::classify`, `read_order`)
- FxEntry.cs: `FxEntry`, with one entry and one document for each version of an effect
- FxData.cs: the schema of each game (`GameFormat`) and the start of the index
- FfxBinders.cs and FfxEffectTable.cs: `binders::{apply, IdScheme, EffectTable}`
- FxBinderOps.cs: `binders::{add_fxr3_effect, remove_fxr3_effect, resource_list}`
- FxResourceFiles.cs: `binders::{add_resource, resource_key}`, the making of a TPF in `import`
- FxResourceImport.cs: `texture_from`, `model_from`, `animation_from`, `extensions` and the whole import as a task, `import_resource`
- FxEffectListActions.cs, FxReplaceEffectAction and the others that change the bank: only what they do with it, as methods with a way back. The actions themselves belong to the packages that offer them.

## Not ported

- **Item:** `TextureEncoder`, `TextureFormats.SuggestFormatByte` and `WithGameFourCC` **Reason:** They are part of `visual-texture-codec`, and `sb-assets` on main had no codec when this was written. `TextureCodec` is a trait with exactly these three, and `import_resource` takes it as an argument.
- **Item:** The commands and queries of the page, and the start of the index by the page **Reason:** They belong to the package of the effect list. It calls `index` in a task.
- **Item:** `SaveScope::Current` **Reason:** Only the views know the open effect. `save` takes the entries to save; `Editor::save` saves everything for now. As in C#, the files of deleted effects, tables and imports go with every save, whatever is chosen.
- **Item:** `GameReadGuard` (`Project_Check_Files_On_Save`) **Reason:** It is a duty of the project's files, not of this editor. The generator turns it off, because it refuses made-up binders.
- **Item:** Links to effects (`Link::Effect`) and moving to the shared `read_options` and `compress_for_save` of `sb-project` **Reason:** Main got these after the port began. They are for the check, after it has merged main. `src/core/files.rs` can go then. The bank also has nothing yet that says that an index failed, which `Resolved::Failed` needs.
- **Item:** The effects of Dark Souls and Bloodborne beyond opening and saving **Reason:** `Fxr1Effect` is a stub in this branch. The bank only uses the neutral API, so the real one needs no change here.

## C# bugs

- **Where:** FxBank.cs, save of a restored or moved effect **Problem:** An effect that isn't loaded counts as changed but is left out of the save (`DirtyEntries` asks for `IsLoaded`). If a save had removed its files before the undo, they are lost. **Handled by:** Such an effect is written with the bytes it was read with.
- **Where:** FxBank.cs, undo during a save **Problem:** If the making of an effect is undone while a save writes it, its files stay in the binders and nothing knows of them. If a deletion is undone while a save removes the records in the tables, the effect has no record any more. **Handled by:** What a save wrote is compared with the bank when it ends. The files are removed by the next save, and the records come back with it.
- **Where:** FxBank.cs, FXR3 save **Problem:** When one binder fails, nothing counts as saved. When an effect can't be written as a file, the save still says that all went well. **Handled by:** Each effect counts as saved when all its binders have it. An effect that can't be written is reported by name, and the others in the binder are saved.
- **Where:** FxBank.cs, save **Problem:** What a save adds to the lists in an effect also goes into the open one, in the middle of its undo steps. **Handled by:** A save writes a copy of its own.
- **Where:** FxBank.cs, `Restore` and `AddNew` **Problem:** They silently take the place of another effect with the same id. **Handled by:** `FxBank::add` refuses an id that is taken.
- **Where:** FxBank.cs, a resource list taken from another mod **Problem:** After a save and an undo, the next save keeps the other mod's list in the binders. **Handled by:** Once a list was replaced, the binders follow the bank's.
- **Where:** FxBank.cs, index **Problem:** One damaged file in a binder, or a copy of the game that can't be read, drops the rest of the binder or all of it, or leaves an effect without content. **Handled by:** Damaged files are left out one by one. Without a readable copy of the game the effects have `VanillaStatus::NoVanilla`.
- **Where:** FxBank.cs, a deleted effect whose table can't be written **Problem:** Its files are gone, so the bank forgets it, and its record stays in the table. The same happens with the record of a new effect whose own binder failed, if that effect is undone. **Handled by:** An effect counts as deleted until its record is gone too, and `unsaved` lists the binder with the table.
- **Where:** FfxBinders.cs, `AddEffect` **Problem:** It throws when all effects of a binder were removed in the same save. **Handled by:** The new one goes to the start, where they were.
- **Where:** FxBank.cs, resource lists **Problem:** Bytes outside of ASCII in a list become `?` when a name is added. **Handled by:** The other lines stay as they are, byte for byte.
- **Where:** FxBank.cs, `Reload` **Problem:** An effect whose files are gone, or that is to be in other binders, counts as saved after a reload. **Handled by:** It only does when it is where it should be.
- **Where:** FxBank.cs, FXR3 save of a deleted effect with versions **Problem:** Only the binders of the main version decide whether the deletion is done. Only Demon's Souls has versions, so it can't happen now. **Handled by:** All versions count.
- **Where:** FxBank.cs, a binder with an id twice (FXR3) **Problem:** The effect counts as changed for ever, and when it is removed one of its files stays. **Handled by:** An effect can have several files in a binder. All of them are written and removed.
- **Where:** FxBank.cs, the second file of Dark Souls II binders **Problem:** The compressed binder and its uncompressed twin are written one after the other, so a failure can leave them different. **Handled by:** They are written as a pair.

Kept as in C#, because they do no harm to the game's files:

- A record that a damaged table can't take is only told in a warning, and is tried again with each save. The effect counts as saved.
- An effect that a save removed and an undo brings back gets a record in every table, also in one where it had none.
- An undo counts as an edit: the effect is unsaved until the next save, even if it is as it was.
- When only some effects are saved, the files of the others are still removed from the binders they are to leave. They get into their new binders when they are saved themselves, and count as unsaved until then.
- An effect can't be moved into a binder that has another version of it. Nothing in the bank refuses that; the effect list doesn't offer it, as in C#.

## Deliberate differences

- The errors that keep a change out (`FX_Data_Id_Taken` and five others) are new texts. C# does without them, or fails.
- `FxEntry::is_new` means that the effect was never saved. In C# it is also set for one that a save removed and an undo brings back.
- `\d` of .NET also takes digits of other scripts in the names of resources. Here only 0 to 9 count.
- When entries are removed and added again, C# may list them in another order, because of how a .NET dictionary uses its free places. Here the order is that of the ids, and of the binders for resources.
- If two binders have the same name in different folders, the first by its path counts as the one with the resources. In C# it is the first in the project's list.
- An import reads the game's sample file before it takes the lock, and keeps it until a save. `stage` therefore takes the sample as an argument.
- A sample in a damaged TPF doesn't end the import. The next texture of the binder is used.
- How much is read at the same time is bound by bytes: 768 MB of binders with what they unpack to, or a single larger one.

## Api

`use ed_fx::core::*;`. Everything is documented in the code, the overview is in `core/mod.rs`.

- `load(cx)` reads the schema and puts an empty `FxBank` in the project's parts. `Editor::load` does this. `index(cx)` finds the effects, with progress in binders. It can be cancelled and called twice. `index_binder(cx, &file)` adds one binder and gives what it left out. `unload(project)`.
- `FxBank`: `effects()` (main versions by id), `all()`, `get(id)`, `entry(doc)`, `versions_of(entry)`, `deleted()`, `has(doc)`, `is_id_taken`, `free_id`, `stem_for`, `vanilla_of`, `version()`, `resource_version()`, `format()`.
- Reading: `load_effect(cx, doc)` in a task without a lock, `open_effect(project, doc)` when it is needed now, `reload(project, doc)`. `source`, `saved_source`, `vanilla_source` and `sources()` give an `EffectSource`, which costs nothing and is read without the bank: `read()`, `to_bytes()`.
- For actions: `new_entry(project, NewEntry)` makes an entry that isn't in the bank, `add(doc)` and `remove(doc)` are each other's way back. `replace_effect`, `set_binders`, `set_alias`, `set_resource_list` and `set_record` give the old value, to undo with the same call. `edit(doc)` gives `&mut FxEffect` of a loaded effect. The action names the documents, for `add` and `remove` those of all versions. `place_in(binder, entry)` and `new_place_in(binder, stem)` make the names for `set_binders` and `new_entry`.
- The aliases aren't saved here: a change of a name also has to go to the project's aliases.
- Resources: `resources(kind)` with `get`, `iter` and `with_id`, `resource_binder(s)`, `resource_stem`, `resource_extension`, `free_resource_id`, `pending_resources`, `stage`, `stage_file`, `remove_pending`, `sample_source`, and `import_resource(cx, &NewImport, codec)`. Call `update_unsaved` of the project after `stage`, `stage_file` and `remove_pending`; `import_resource` does it.
- Saving: `save(cx, |project| entries)`, `unsaved_entries(project)`. `close_unused(project)` closes the entries that nothing leads to, for example after an import that was given up.
- `binders`: everything for sfx binders that needs no project, for the merge and the import of mods.

## For the merge

- The program needs `Assets/FXR` (the two schemas) beside itself. The list of folders in `.github/workflows/tauri.yml` for the Windows program doesn't have it, and the comment in `tauri/ci/check.sh` about sparse checkouts doesn't either. The tests of ed-fx read the schemas too.

## Changed existing

- `tauri/Cargo.toml`, `tauri/headless/Cargo.toml`, `tauri/headless/src/lib.rs`: a line each.
- `tauri/Cargo.lock`: the `ed-fx` package.

## New dependencies

- None. ed-fx uses flate2, indexmap, parking_lot and tracing, which were there.

## Tests

91 tests, 18 of them in the modules. They compare with fixtures that the real `FxBank` made with real projects, and with what must hold after any change.

- 19 small projects of all eleven games with 189 steps and 51 saves: change, add, delete, delete and make again in one save, other ids and binders, lists, tables with removed and restored records, imports of each kind, missing files, a binder that comes later, some with files of the mod from the start. After each save the whole index is compared, and each binder without its compression byte for byte. At the end the files are read again and must give the same bank.
- 170 random binders of the older games with random edits, 90 of the newer ones, 220 with new resources, and 23 imports.
- In Rust: every change undone and redone with `assert_undo`, changes of every kind while a save runs, a binder that fails, an effect that can't be written, damaged tables, binders and files, a cancelled index, an effect that is deleted while it loads, and a game copy that can't be read.
- Random sessions of 70 steps in three games, with undo, redo, imports and saves of which some fail. At the end the files must have what the bank says. 5 seeds run each time. 75 seeds passed once, but before the last change of the code (a deleted effect waits until its records are gone), and with a check of the tables that let records of undone effects pass.
- Damaged input: 6,800 binders, 80 projects that are read, changed and saved, and 5,000 imports. None may panic.
- 64 lines of the code were changed one at a time to see that a test fails. 43 did. Most of the other 21 got a test, a few change nothing that can be seen. A second round with 24 changes was stopped after 11, which all made a test fail. So these have a test that was never seen to fail: the documents of a table's file, samples that are dropped after a save, an import that comes during a save, waiting imports that are no samples, mipmaps and header of a console texture, the format for a console without known formats, and `free_id` below 0.

## Left for the next agent

1. Merge main, then use its `read_options` and `compress_for_save` instead of `src/core/files.rs`.
2. `Resolver` for `Link::Effect` in `src/core/links.rs`, with a state for an index that failed and `doc-changed` when the index ends and when effects come, go or get another id. Nothing of this is there.
3. The real `Fxr1Effect` in place of the stub, and the real texture codec for `TextureCodec`.
4. The check by someone else (`fx-core-check.md`) isn't written.

Traps:

- `index_binder` reads a file without the lock. If a save writes the same binder in between, the bank may note what the file had before. No test covers this, and nothing guards it.
- The faults were tried by a script that changes a source file and puts it back. If it is stopped, look at `git diff` before a commit.
- A task sends progress only 50 ms after its last event. The test of the cancelled index waits for that.
- With `UnsavedRule::AnyEdit` an undo leaves the document unsaved, so tests that expect `unsaved()` to be empty have to save first.
- The generator turns off `Project_Check_Files_On_Save`, else the game read guard refuses its binders.

## Unverified

- No real game files were available. All binders in the fixtures are made up with the C# library, after what the C# code and its comments say about the games. Each game's effects should be indexed once, changed and saved, and the list, the binders and the tables compared with those of the C# app.
- Time and memory of the index with real binders. Elden Ring's are hundreds of MB.
- Binders with Oodle compression: the library isn't here, so all fixtures use the others. Reading, writing and the check of what was compressed are those of the param bank.
- Encoding of textures: C# uses DirectXTex, which doesn't run here. Which format is asked for is tested with a simple codec.
- Reading the effects of Dark Souls and Bloodborne, which is a stub in this branch.
- `headless` was not built or tested with ed-fx registered in it. Only `-p ed-fx` was ever built, on Linux x64.
