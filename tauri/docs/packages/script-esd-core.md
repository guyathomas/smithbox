# script-esd-core

`ed-esd/src/esd_core`: the ESD files of a project (talk scripts and the other state machines of the games) and all that is done with
them. It registers the `Editor` for `esd`, the `Resolver` for links to talk scripts and the commands `esd/*`. Specification: map-script
§1, §4, §11 and map-script-2 §12, §13. The files of Demon's Souls and the entries of binders are in `sb_fx::esd` (script-esd-dlse-edd).

## What it exports

```rust
// The model. States, conditions and commands are named by ids, because lists of a machine share them. An id is also a number (`uid`)
EsdModel: machines() -> &IndexMap<i64, Arc<Machine>>; machine(id); esd[StateId], esd[ConditionId], esd[CommandId]; from_esd, to_esd, ..
Block::{State, Condition, Command}; model.find_state(uid), find_condition, find_command       // for numbers that the page sends
Editing                                                             // reads as the model and notes what is changed: add_*, *_mut, clone_*

// bank: the files of the project
EsdBank (a Part): catalog; containers(); container(DocId); find(name); files_of(&container); file(id); model(id); find_block(uid)
load; open(&TaskContext, DocId); unload; pending_files; history(view)
edit(&mut Project, view, file, name_key, |&mut Editing| Result<R>) -> Result<Option<(R, Changes)>>       // one undo step, whatever it changes
EsdAction::new(..)                                                  // the same without doing it: for a group, or a live value
duplicate_file, add_blank_file, rename_file, delete_file; duplicate_container, new_binder, delete_container; bank.*_refusal, suggest_stem
set_comment(&TaskContext, block, text); change_comment(&mut Project, block, text) with an edit; file.comment(block); kind_of(&path)
set_alias(&TaskContext, &Named, name); file.machine_name(..), state_name(..)

// What the windows show
layout::rows(&model, &machine) -> Vec<Row>                          // the state view; Row goes to the page as it is
structure::Code::new(&model, &machine): .rows(..) the code view, .walk(), .count(Flow), .is_cut()
layout::{sub_machine, machine_label}; model.reference_counts, call_counts, callers, unreached, arg_count, targets, callees, talk_list_slots
expr_text::{format, parse, compile, recompile, replace_at, wrap, new_call}; catalog::{Catalog, KindCatalog}; roles::{Role, call_around}
search::{find, calls_to}; checks::{check, check_machine, Surroundings, transitions_to}

// Edits of whole states and machines, each with a Refusal that has a localization key
structure_edit::{insert_after, insert_call, add_branch, remove_step, move_command, new_machine, new_entry_machine, duplicate_machine,
                 delete_machine, branch_target, step_target, check_delete_machine, next_state_id}
compare::{Comparison, Renumbering, Copier, same_header, same_file}  // for the merge
```

A container is one document, `DocKey::new("esd", "<path>")`; files in it have ids of their own. Histories: `HistoryId { editor: "esd", view }`.
A closure given to `edit` can't use the project: get texts before it.

Commands: queries `esd/containers`, `files`, `machines`; tasks `esd/open`, `comment/set`, `alias/set`. IDs of machines and states are texts
for the page, since they have 64 bits. `esd/containers` names no documents: ask again after each `doc-changed`.

## What differs from C#

- **Conditions can hold themselves and each other** in a damaged file, or be shared so often that a view would never end. Everything here
  walks them once, without recursion. Above 100,000 rows in a machine, a condition that was shown already isn't opened again: its row has
  `isCut` and `Code::is_cut()` is true. Such code must not be turned back into a machine.
- **An expression has at most 500 levels**; a text with more is refused (`ESD_Text_Too_Deep`), and so is a null character, which C# writes
  into code that it can't read.
- **An edit is made on a copy** and swapped in, so that one that fails changes nothing.
- **Comments** are also written when only the places of their blocks changed; in C# they are then at other blocks after a restart. A comments
  file that can't be read is kept as `.json.bak`, and one that becomes empty goes to `.backup`.
- **Undoing a new or copied container after a save** marks its file for deletion with the next save. C# leaves the file in the project.
- New containers are written before others are deleted, as they can be made from one that goes.
- A loose ESD that can't be read can't be copied. C# makes an empty container of it that is never saved.
- Deleted files go to `.backup/<time>_deleted`, also comments, for which C# has `Comments/.archive`.
- Two views can delete the same thing; undoing and doing again in one doesn't bring back what the other deleted.
- Making, deleting or reverting a whole container is refused while a save runs. In C# nothing else can happen then.
- After a save with deletions, only the steps of those containers leave the history, not all.
- The compression that the user chose isn't used for files that have none.
- A link to a talk script answers "reading" while its container is read; C# stops until it is. One thread per project reads what links ask for.
- New IDs of states and machines never wrap around or hit one that is taken.
- Some signs, such as `½`, count as digits or letters in a text. They are errors in both, at times with another message.

## Bugs in the C#, besides these

- An ESD that can't be read, is deleted, and comes back by an undo after a save leaves a binder that can't be saved. The same here.
- A copy of a binder that isn't saved yet can't be saved before that one is.
- A copy of a binder leaves out ESDs that can't be read, without a word. The same here.
- `EsdLayout.Build`, `EsdStructure.Branches` and `EsdCompare.SameCondition` recurse without a limit.
- `EsdEditCommands.DeleteStateRefusal` protects state 0, but a machine starts at the state with the lowest ID.
- `ESD_Edit_Remove_Step_Refused` says that only an empty state can be removed; its commands are deleted with it.
- `ESD_Text_Hint` names `op96`, which isn't an operator.

## Left to the others

- script-esd-ui: the texts of rows (from the model and the catalogue), selection, filters, and the commands for edits: this package has the
  functions and refusals, but no command calls them. Adding, copying and deleting a state is in `EsdEditCommands.cs`; `next_state_id`,
  `Editing::clone_state` and `insert_state` are for it. A row with `isCut` needs a text. `EsdEditor::reveal` and `navigate` belong into
  `bank/loading.rs`; `navigate` checks only that the container is there, and the page opens and selects. `SaveScope::Current` saves everything unsaved.
- script-esd-code: `Comparison::machine_in_order` is what `EsdStructure.Canonical` was for. Parse long texts in a task: brackets 500 deep take almost 1 MB of stack.
- script-esd-merge: `Copier` for theirs; the bank can't yet list a container that the merge has just written (`EsdBank.AddFiles`) or take an ESD made
  from bytes (`NewFile::insert` in `bank/files.rs` is private); `ProblemKind` has data, so counting problems by kind needs its own names.

## For the maintainer to check

1. `SMITHBOX_GAME_DATA=<game_data.txt> cargo test --release -p ed-esd --test esd_core_whole -- --ignored --nocapture installed`: reads all ESDs of
   each installed game, looks at every machine, changes one ESD in each container in a project of its own, saves, and reads all again. It prints
   what can't be read and which expressions don't come back from their text with the same bytes.
2. A project saved here opens in the C# program with the same change and comments, and the game runs the changed script: one of each of
   DES, DS1R, DS2, DS3, ER. This needs the pages (script-esd-ui).
