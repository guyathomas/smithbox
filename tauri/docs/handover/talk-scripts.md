# Handover: talk scripts (ESD)

Written on 2026-12-23 for an agent that knows nothing of the sessions before. The text can go into `tauri/docs` as it is.

## State

| Package | Where | State |
|---|---|---|
| script-esd-dlse-edd | `crates/sb-fx/src/{esddlse.rs,esd/}` | Done, checked by a second agent, merged as [pull request 40](https://github.com/guyathomas/smithbox/pull/40) |
| script-esd-core | `crates/ed-esd/src/esd_core` | Done, each part checked by a second agent. [Pull request 62](https://github.com/guyathomas/smithbox/pull/62), branch `claude/esd-core-179806197721236` |
| script-esd-ui | `crates/ed-esd`, `ui/src/editors/esd` | Not begun. The next step |
| script-esd-code, script-esd-merge | the same crate | Not begun |

No unfinished work is on a branch or only on a machine. **There is no page yet**: a user of the program sees nothing of this, except that links
to talk scripts in other editors show the name of the script.

What it does: finds the ESD files of a project and its game (talk scripts and the other state machines), reads containers when they are
needed, and saves them. Edits with undo, comments, aliases, expressions as text and back, the code structure of a machine (if, loops, calls), search,
checks, comparison for the merge. Demon's Souls has a format of its own, which is converted to the common one.

Read `tauri/docs/packages/script-esd-core.md` first: all functions and commands, every intended difference from the C# app, and the bugs
found in it. The files of Demon's Souls are in `tauri/docs/formats/esd-dlse.md`. The C# source is `src/Smithbox.Program/Editors/ESD Editor/`.

## Next step: script-esd-ui

The specification is `map-script.md` §4 (ESD Editor) and the ESD table in `map-script-2.md`; `ui/src/bindings/ed-esd/esd_core.ts` has the types.

1. Commands so far: queries `esd/containers`, `esd/files`, `esd/machines`; tasks `esd/open`, `esd/comment/set`, `esd/alias/set`. **No command makes an
   edit yet.** The functions and their refusals are there (`structure_edit`, `EsdBank::edit`), and the page decides which commands it needs.
2. `esd/containers` names no documents, so ask again after each `doc-changed`. The other answers have `docs`.
3. `layout::rows` gives the rows of the state view and `structure::Code::rows` those of the code view, ready for the page. Their texts aren't made
   yet: they come from the model and the catalogue (`expr_text::format`, `catalog`). A row with `isCut` needs a text of its own.
4. Adding, copying and deleting a state is still to port from `EsdEditCommands.cs`; `next_state_id`, `Editing::clone_state` and `insert_state` are for it.
5. `EsdEditor` in `bank/loading.rs` has no `reveal`, and its `navigate` only checks that the container is there. The page has to open and select.
6. `SaveScope::Current` saves everything unsaved, until the views say which file they show.

## What other packages have to know

- `packages.tsv` lists only script-esd-dlse-edd and core-app-host before script-esd-core. It also uses core-reference-helpers, `ed-param` (the
  bank) and `ed-project` (aliases). That matters only for the order.
- `Link::TalkScript` and `Link::MapGimmick` are answered here. Reading happens on one thread per project; until then the answer is "reading",
  and a `doc-changed` follows.
- Found by reading, not reproduced, in `ui/src/lib/api/resource.svelte.ts` with `ui/src/lib/props/PropertyGrid.svelte`: a `doc-changed` that comes while
  the first request for a newly selected object is on its way is judged by the old answer, so a link can stay at "---". Comparing the answer's
  version with the newest event would fix it. A grid that was asked for before the ESD or Param Editor was loaded shows plain numbers until
  it is asked again; the load of `ed-param` sends no `doc-changed`.
- script-esd-merge: the bank can't list a container that the merge has just written (`EsdBank.AddFiles` in C#), and `NewFile::insert` in
  `bank/files.rs`, which takes an ESD made from bytes, is private.

## Traps

- IDs of states and machines have 64 bits, so they are texts for the page. Lists of a machine share states, conditions and commands: name them by
  their id, never by their place.
- A closure given to `EsdBank::edit` can't use the project. Get names and texts before it.
- A machine with more than 100,000 rows is cut (`Code::is_cut()`). Cut code must not be turned back into a machine.
- Parse long texts in a task, not on the main thread: brackets 500 deep take almost 1 MB of stack.
- A thread that this crate starts by itself has to run inside `sb_core::app_host::crash::guarded`; otherwise a panic there ends the program.
- Deleting an ESD that can't be read, saving, and undoing leaves a binder that can't be saved. The C# app does the same.
- The reference data is made in `tauri/parity-app` with the generators `EsdDlseEdd`, `EsdCoreText`, `EsdCoreStructure` and `EsdCoreBank`. On Linux, C# splits
  the names of binder entries only at `/`, so such names differ there from Windows.
- Tests: `cargo test -p ed-esd`. `tests/esd_core_common/mod.rs` makes the project that they share.

## Never verified

Nothing was run on Windows, in the app, with real game files or with real Oodle. All tests use made-up files. Two random comparisons with the C# app were
made: several hundred thousand cases for the files of Demon's Souls, and 1,700 projects for the bank, where only the upper and lower case of file
names on Linux differed.

For the maintainer:

- Real game files, no page needed: `SMITHBOX_GAME_DATA=<game_data.txt> cargo test --release -p ed-esd --test esd_core_whole -- --ignored --nocapture installed`
  reads all ESDs of each installed game, changes one per container in a project of its own, saves, and reads again. It prints
  what can't be read, and stops with an error at a machine that is too large to be shown whole. The ESD Editor, the links to talk scripts and the ESD merge rest on it.
- Real game files, with the pages (script-esd-ui): a project saved here opens in the C# program with the same change and comments, and the game runs the
  changed script. One each of Demon's Souls, Dark Souls Remastered, Dark Souls II, Dark Souls III and Elden Ring. Every save of ESDs rests on it.
- Windows: the names of binder entries (`N:\...`), and long expressions without a stack overflow.
- Oodle: saving binders that were compressed with Kraken (Sekiro, Elden Ring and later).
