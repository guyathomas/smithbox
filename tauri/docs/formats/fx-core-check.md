# Check: fx-core

What the agent that checked it reported. The check had a time limit of 45 minutes, so it went for what can lose a user's work: saving, reading beside a save, deletions, ids that are used again, tables and lists. The formats of the binders were only read, not compared on new inputs.

It also did what was left when main was merged: the shared `read_options` and `compress_for_save` (`src/core/files.rs` is gone), and the links to effects.

## New

- `links.rs`: the `Resolver` for `Link::Effect`. While the effects aren't found, also when nobody has looked for them yet, it says `Reading`. It says `Failed` when the index failed.
- `IndexState` in the bank (`index_state()`): `Unread`, `Failed` with the reason, `Done`. The index fails when no binder at all can be read, for example because the Oodle library is missing. C# shows an empty list then, and says of each id that there is no such effect. `index` can be called again.
- `doc-changed` when the index is done or failed and after `index_binder`. The history sends it when effects are added, deleted or restored, or change places with one of another id.
- `indexing/adding.rs`: `index_binder`, which was in `indexing.rs`.

## Found and fixed

- **Where:** `index_binder` **Problem:** The race that the author left open. With what a binder had before a save, deleted effects came back as new entries, and effects went back into binders that they had left. While a save ran, an effect whose making was undone could get a second entry. **Fix:** It waits for a save that runs, and reads again if one began since. The bank counts the saves. Tests: `races.rs`, one of them with saves and `index_binder` in two threads.
- **Where:** `import_resource` **Problem:** The sample of the game that an import had read before a save, or knew from before, was kept for the next imports although the save had replaced the file. **Fix:** It is only kept if no save began or ended since. Test: a_sample_from_before_a_save_isnt_kept.
- **Where:** `reload` after a save that failed for some binders (also in C#) **Problem:** The effect counted as saved, while the binders that were written kept the content that the user had dropped. **Fix:** `FxEntry` knows that its binders aren't the same, and it stays unsaved. Test: dropping_what_a_save_wrote_in_some_binders_only_isnt_saved.
- **Where:** saving a moved effect (also in C#) **Problem:** If the new binder failed, or the effect couldn't be made into a file, it was still removed from the old binder. Then no file had it. **Fix:** Binders that get an effect are written before those that it leaves, and it stays there if it got into none. Effects that change places in one save aren't covered: one of the binders has to be the first. Test: an_effect_whose_new_binder_fails_stays_in_the_old_one.
- **Where:** records in the tables of Dark Souls II, an id used again **Problem:** An effect is deleted, another gets its id, that is undone, and a save removes the record. When the deletion was undone too, the first effect had no record any more: the bank had kept it for the second. C# does this right. **Fix:** Each effect that had the id keeps a copy. Test: a_record_goes_back_to_the_first_effect_with_the_id.
- **Where:** the same with a save after each step (also in C#) **Problem:** The restored effect got the record of the second one, because the table had one for the id. **Fix:** Its own is written over it, and the second one's is kept for a redo. Test: a_restored_effect_has_its_own_record_and_not_that_of_the_next_with_the_id.
- **Where:** `close_unused` during a save **Problem:** A new effect whose making was undone while a save wrote it could be closed before the bank knew of its files. They stayed in the binders, and nothing could remove them. **Fix:** It does nothing during a save. Test: nothing_is_closed_during_a_save.
- **Where:** `index_binder`, an id used again (also in C#) **Problem:** The file of a deleted effect counted as that of a new effect with the same id and content. The next save removed the file, and then failed because the new effect's was missing. Found by the random sessions. **Fix:** A file of a deleted effect is left out, as when the contents differ. Test: a_file_of_a_deleted_effect_isnt_that_of_the_next_with_the_id.
- **Where:** `index_binder` with a binder that the bank has (also in C#) **Problem:** An effect that was to leave the binder was put back in, textures were listed twice, and taking an import back took the binder's own file out of the list. **Fix:** What is known stays as it is. Test: a_binder_that_is_added_again_changes_nothing.
- **Where:** `index_binder` in Dark Souls II **Problem:** When an effect from a binder without tables was deleted, its record stayed in the tables of the others. C# removes it. **Fix:** The bank looks for a record of it. Test: the_record_of_an_effect_that_comes_later_goes_with_it.
- **Where:** `set_binders` (also in C#, whose list doesn't offer it) **Problem:** An effect of Demon's Souls could be moved to a binder that has another version of it, and one file was written over the other. **Fix:** It is refused, with the new text `FX_Data_Other_Version`. Test: in what_cant_be_done_changes_nothing.

## Found and left

- When only some effects are saved, those that were moved and aren't among them are still removed from their old binders, as in C# and as the task asked. Until they are saved too, no file has them. If the user then closes the project without saving, they are gone from the mod. The package that adds `SaveScope::Current` should decide about that. The place is `FxBank::removals`: leave out what isn't chosen.
- Effects that change places in one save: if the second of the two binders fails, one effect is in no file until the next save. It stays unsaved.
- A file that somebody else took out of a binder can't be saved into it again: the save says that the effect is missing, as in C#. The way out is to take the binder away from the effect, save, and add it again.
- In a damaged binder of the newer games that has two files with exactly the same name, only the first one is written and removed, as in C#.
- `packages.tsv` doesn't say that `visual-fx-core` needs `core-reference-helpers`. It does now.

## Checked and right

- An effect that is reloaded during a save stays unsaved, because the file has what was dropped.
- `load_effect` needs no such guard: it reads from memory, and the revision tells whether the content is still the same. `index` neither: nothing can be saved before it is done, and `load` waits for saves.
- Deleting and making again in one save, in all orders of undo and redo, also with a save after each step.
- The compression of a binder stays its own, as in C#: `ParamEditor_CompressionOverride` isn't used by the FX Editor.
- The random sessions now also change, delete, undo, redo and reload effects while a save runs, use ids again in every game, and add binders again. 60 seeds passed at the end, once. Two runs before that stopped early: the first at the fault with the file of a deleted effect, the second at a check in the test that was wrong.
- 16 faults, put into saving, `index_binder` and the index by hand and taken out again. 11 were caught at once. For the other five a test was made stricter or added: `index_binder` when another project was loaded meanwhile, no count at the end of a save, the order of the binders, a kept record that is overwritten, and a moved effect that is still in its old binder.

## Only read

- `FxBank.cs`, `FxBank.Resources.cs`, `FxBank.IndexBinder.cs` and `FxBinderOps.cs` beside the Rust. `FfxBinders.cs`, `FfxEffectTable.cs`, `FxResourceFiles.cs` and `FxResourceImport.cs` were not compared again: there are only the author's fixtures for them.
- What happens when the search for effects panics: the bank gets the state `Failed`. No test makes it panic.
- That a missing Oodle library makes the index fail. The test uses damaged binders.

## Not verified

- No real game file was available, as before. The list of what to try is at the end of `fx-core.md`.
- No new inputs from a changed generator, and no fixtures were added.
- Tested on Linux x64 only.

## Traps for whoever goes on

- What is read of a binder without holding the project must not be put in the bank if a save began meanwhile. Note `FxBank::saves()` first and compare it afterwards, as `index_binder` does. If the read started while a save ran, that isn't enough: call `wait_for_saves` before.
- `on_saved` only runs for files that were written. What has to be known of a file that failed goes another way: see `FxEntry::is_uneven`.
- Two entries can have the same id: a deleted one and the one in the bank, or one whose making was undone. Whatever looks something up by the id has to say which one it means. The records in the tables belong to the id, not to the entry.
- A test can do something between the read of a binder and its use with a log subscriber: see `index_while` in `races.rs`.
- `ED_FX_SEEDS=60 cargo test -p ed-fx --test core long_sessions` runs more random sessions than the usual 5.
