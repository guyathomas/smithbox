# script-text-core

`ed-text/src/text_core`: the texts of a project and its game. It registers the `Editor` for `text`, the service `TextLookup` and
the commands `text/*`. Specification: map-script §1, §2, §11 and map-script-2 §12, §13, §16.

## What it exports

```rust
pub struct TextBanks { pub primary: TextBank, pub vanilla: TextBank, pub others: Vec<TextBank> }        // a Part, as is TextAssets
bank.containers() -> &[Container]; bank.at(&VfsPath); bank.container(id); bank.of_language(..); bank.twin(&container, language); bank.docs()
Container { id: u32, file, language, folder, .. }; .fmgs() -> &[FmgDoc]; .fmg(id); .is_read(); .problem()
FmgDoc { id: DocId, fmg_id, name, naming, .. }; .entries(); .uids(); .index(entry); .first_with_id(i32); .with_id(i32); .internal_name(); .changes()
banks.doc(DocId); banks.container_of(DocId); banks.find(entry) -> Option<(&FmgDoc, usize)>; banks.doc_of(entry)         // also after a deletion
banks.edit(DocId) -> Result<DocEdit>                 // set_text, set_id, insert, sort, reorder. Only actions call it
banks.diff(DocId) -> Option<Arc<FmgDiff>>; fmg_status; entry_status; vanilla_entry; vanilla_doc                       // always current

// Actions. None: nothing to do, no step. `.shown_in(view)`: what an undo or redo selects. `.described(..)` renames the step
SetTexts::new(&Project, Vec<(entry, Option<String>)>); SetTexts::to_translate(&Project, text)        // the prefix of a language sync
SetIds::new(&Project, Vec<(entry, i32)>); DeleteEntries::new(&Project, Vec<entry>); SortEntries::new(&Project, DocId)
AddEntries::new(&Project, Vec<NewEntry { fmg, id, text }>); AddEntries::copies(&Project, &[(entry, i32)]); .entries()
with_groups(&Project, &[entry], grouped); duplicates(&Project, &[(entry, wish)], grouped); check_id(..); group_of(&banks, &assets, entry)

find_text(&Project, role, id, offset) -> Option<FoundText { container, fmg, index }>       // for links; TextLookup gives only the text
texts_of_role(&Project, role) -> Vec<FoundText>; fmgs_of_role(..) -> Vec<&FmgDoc>           // all to pick from (EMEVD, ESD), by ID
reference_of(&banks, entry, Reference::{Vanilla, Language(..)}); reference_container(..)
searched(&Project, SearchIn, for_replacement) -> containers; Search::new(term, SearchMatch, ignore_case).run(fmgs) -> Vec<Hit>
read_containers(&TaskContext, &[id]); load; preload; load_other(&TaskContext, name, &ProjectModel); unload
save_containers(&TaskContext, &[id]); pending_files(&Project, Option<&[id]>)
language_of, language_named, languages_of, primary_language_of, display_name, is_unused, export_folder, export_file_name
read_stored, write_stored, StoredFmgContainer, TextExportList                              // the files that C# exports
TextAssets { descriptors, groups, templates }
```

Documents are `DocKey::new("text", "<path>|<FMG ID>")`, in Dark Souls II `"<path>"`; histories `HistoryId { editor: "text", view }`.
Several actions as one step: `project.group(..)`. An action on texts needs no loop: each takes any number of entries in any FMGs; of several
changes of one entry the last counts. An undo or redo never fails for what another view did: as in C#, it also changes entries that are deleted.

Commands: queries `text/containers`, `container`, `entries` (at most 1000 at once), `deleted`, `entry` (with its group), `find`; edits
`text/entry/set-text`, `set-id`, `add`, `duplicate`, `delete`; tasks `text/read` and `text/preload`. `grouped: null` is what the
user has set. `tables.rs` is written by `parity-app` from `TextCategorization.cs`: `ScriptTextCore`.

Speed (release, 100 FMGs with 60,000 texts, the project's and the game's copy, 4 cores): load with comparison 30 ms, 10,000 lookups 1.5 ms,
the first of a role 25 µs, comparison after an edit 50 µs, save 26 ms. Without Kraken.

## What differs from C#

- **A save leaves the order of the list.** `FMG.Write` sorts the entries in the open editor too; here only the file is sorted. The bytes are the same.
- **FMGs with the same ID in one binder** each keep their own texts and are compared with their own copy. C# writes the first into all of them.
- **Entries with the same ID** are compared in pairs, and an FMG with more or fewer of them than the game's is `Modified`. C# compares all
  with the game's last, so that untouched files look modified.
- **An FMG that has left the file since it was loaded** makes the save fail with a message. C# loses the edit and clears the mark.
- **"Primary Language" in the preferences works**, by its folder in the descriptors ("Portuguese" of DS1 and DS2 is `PortugueseLatin`).
  `TextEditor_Primary_Category` counts while it is English. After a change in an open project, lookups miss what isn't read until `text/preload` ran.
- Loose FMGs of other languages (Dark Souls II) aren't read with the editor either. DS2 files get names from the descriptors.
- A container of another language with damaged compression is in the list, with a `problem` once it is read. C# leaves it out while loading.
- An FMG or container without a copy in the game is `Added`, its entries `NoVanilla` (C#: `Unchanged`). The state of a container that is read
  comes from its texts, not from its file.
- Adding or duplicating with a given ID that is taken is refused, as changing an ID is. Changing an ID to itself, or a text to itself, is no step.
- An undo of a grouped edit selects the entry that was meant, not the last slot. A step of one entry isn't called "x1".
- The history names a step by the ID its entry had when it was made, C# by the one it has now.
- An entry is in a list once. In C# it is there twice when one view brings it back and another adds it again.
- Of equal candidates a lookup takes the first in the list; C# has no order. A global search lists an entry once.
- A FMG without a name in the tables is logged when it is loaded, not whenever it is drawn.

## Bugs in the C#, besides these

- "FMG Descriptor Registry.json" is asked for in a spelling that only Windows finds.
- Two FMGs of Nightreign have the grouping "Descriptio", so that the grouped file list leaves them out.
- The lists of languages have `Portuguese` for DS1R and DS2, which no container is; `languages_of` corrects it.
- The container list of DS2 and DS2S shows "Unknown" for every file. Its descriptors have "Aldia's Kee" for "Keep".
- `Math.Abs(int.MinValue)` in `TextFinder` throws; `List.Sort` in `FMG.Write` may swap entries with the same ID in lists of more than 16.
- A loose FMG that is compressed would be saved without its DCX.

## Left to the others

- script-text-ui: views, selection, filters, the shortened list texts. The list of entries depends on them, so there is no `ListSource` here.
  `TextEditor::reveal`, `navigate` and `SaveScope::Current` belong into `loading.rs`, as an editor is registered once; until then `Current` saves
  everything unsaved. A reveal can name an entry that isn't there: show the FMG that `doc_of` gives. After a failed `text/read` ask for the list
  again. An empty field of an entry without a text is null, not `""`, which would be a change. Call `text/preload` when the primary language changes.
- script-text-tools: the regular expressions of a replacement (`searched(.., true)` says where; texts that are null don't count), exports, language
  sync. `FmgDiff` is also what `FmgDifferenceFinder` needs. script-text-merge: `load_other`, `read_containers`, `diff`, `banks.remove_other`.

## For the maintainer to check

1. `SMITHBOX_GAME_DATA=<game_data.txt> cargo test --release -p ed-text --test text_core -- --ignored --nocapture installed`: loads, edits and saves
   all containers of each installed game in a project of its own, and prints the times and what can't be read.
2. A project saved here opens in the C# program, and the game shows the changed text: one of each of DES, DS1, DS2, ER.
3. Dark Souls II: whether the file names that the list shows are the right ones. They come from "Fmg Descriptor Registry.json", which C# never shows.
