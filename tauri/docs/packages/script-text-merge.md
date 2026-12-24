# script-text-merge: the text merge, and what all merges share

`sb_core::merge` and `$lib/merge` are for every editor; `ed-text/src/tools/merge.rs` and `ui/src/editors/text/tools/Merge.svelte` are the
first to use them. C#: `TextMerge.cs`.

## For the merges of the other editors

- `MergeFrom` says where the other side is. `other_project` gives the files of another project, open or not; `mod_folder` those of a mod
  without the game's, also when the user picked a folder further in.
- `Plan<G, I>` has groups (files) with items. `G` and `I` are the editor's own. An item has a kind and a choice; the tick of an item that isn't
  a conflict is the choice `Theirs`. `taken()` gives what to apply.
- `Plans<P>` keeps one per view. Forget it when the view is closed and when the editor is loaded again.
- An editor answers `<editor>/merge/{analyse,state,choose,include,clear,apply}` and the list `<editor>/merge` with `MergeRows`. The cells of a
  row begin with `Item::cells`: kind, choice, name, text, then the versions of the game, of the project and of the other side.
- `MergePanel` has the source, the conflict mode, the buttons and the plan. It takes the options of the editor as a snippet. Add the editor to
  `MergeEditor` in `types.ts`. Its texts are those of the Text Editor (`TEXT_TextMerge_…`).
- Not there yet, as texts don't need it: the choice `NewID`, adding whole files, links between items (EMEVD, ESD), and a list of problems.

## Commands of the Text Editor

| Name | What it is |
|---|---|
| `text/merge/languages` | Those the project has, and which are merged by `TextEditor_Merge_Languages` |
| `text/merge/analyse` | A task. Reads the other side, compares, and closes it again: the plan has a copy of the texts |
| `text/merge/apply` | One step of undo |
| `text/merge/{gaps,fill}` | Tasks: what the last merge added and other languages lack, and adding that |

## Different on purpose

- An entry that was edited after the analysis is left alone and counted as skipped. C# writes over it unless it was deleted.
- Files that couldn't be read are named above the plan. In C# only the log has them.
- Another source or other languages also stop an analysis that is running.
- "Add to Other Languages" goes by the texts and languages as they are then, so an undone merge has nothing to add.
- Entries without a text don't get the mark of Language Sync, as in C#; the sync itself marks them.
- The other project of the list can be closed. It is only opened for the analysis.

## Tests

`cargo test -p ed-text --test merge`, `pnpm vitest run src/editors/text/tools/merge.test.ts` and `e2e/script-text-merge.spec.ts`. The merge wasn't
compared with the C# program.

## To check with real files

- Elden Ring: a merge with a downloaded mod folder, and with another project. The numbers above the plan are those of the C# program.
- Analysing all languages takes a few seconds at most.
