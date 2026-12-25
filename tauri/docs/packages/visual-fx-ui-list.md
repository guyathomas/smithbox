# visual-fx-ui-list: the list of effects of the FX Editor

`ed-fx/src/ui_list` and `ui/src/editors/fx`: the list with its filters, what is done with whole effects, and three tools. C#:
`Editors/FX Editor/GUI/{FxEffectList,FxEffectListDialogs,FxToolWindow}.cs`, `Framework/{FxSelection,FxViewHandler}.cs` and
`Tools/{FxSearchTool,FxReferencesTool,FxResourcesTool}.cs`. What reads, edits, checks and saves effects is in the rest of `ed-fx`
([visual-fx-core](../formats/fx-core.md), [visual-fx-edits](visual-fx-edits.md)).

## Where

- `ui_list/views.rs`: the part `FxViews`, with what each view shows: the picked effects, the shown version of one of them (`shown`), and
  the selected part of it (`item`). The tree and the inspector read these from `fx/view/info` and set them with `fx/view/select-item` and
  `fx/view/select-version`. `fx/view/go` shows a node or an action by its place, also of an effect that isn't open yet.
- `ui_list/list.rs`: the list `fx/effects`. Its rows change with documents that nobody has seen before, so the page takes every
  `doc-changed` of the project as a reason to ask again.
- `ui_list/effects.rs`: a copy, binders, deleting, reverting, another ID. Each is one step to undo. `files.rs`: import and export.
  `search.rs`, `resources.rs`: behind the tools.
- `ui/shared.svelte.ts`: `useEffects`, which every panel and tool calls. The first one starts `fx/index`. What a project keeps while no
  panel shows it is in `Shared`: the scans, the last search, and what the list of each view filters.
- `fx/select/<id>` is a link to an effect. Before the effects are found it waits for them.

## Different on purpose

- "Reload Effect" asks first, because the changes and the steps to undo are lost.
- A search gives what it has found when it ends, not while it runs. Cancelled, it gives nothing; in C# the results so far stay.
- "Used By" and "Starts" in the menu are asked for when it opens.
- An alias is saved with the button of its dialog. Leaving the field doesn't save it.
- The search tool finds actions in effects of the older games, too. C# finds none there.
- Two effects of which one can't be read say so in the comparison. C# opens nothing.

## Left to others

- "Merge from File", with its button: visual-fx-merge.
- The tree, the inspector and the curves: visual-fx-ui-tree. Until then a click on a found action selects it, but nothing shows it.
- The tools Preview, Grid and Rendering: visual-fx-viewport. In-Game: visual-fx-reloader.

## Tests

`cargo test -p ed-fx --test ui_list`, `pnpm vitest run src/editors/fx`, and `e2e/visual-fx-ui-list.spec.ts`, which goes from opening a
project over a copy, another ID, a comparison, a file out and in, a deletion, an alias, the project check and the tools to the saved
binders, with `tests/fixtures/ui_project`. Its effects are made up, and the Game File Check rightly refuses them, so the test saves with
"Save Anyway".

Nothing was compared with the running C# program, and no effect of a real game was opened.

## To check with real files

- The list of an installed game is as in the C# program, also with each filter and grouped by binder, and scrolls well with all effects.
- An effect copied into the binder of a character, saved, plays in the game.
- After "Change ID" the effects that started the old one start the new one in the game.
- An exported effect can be imported by the C# program, and the other way round.
- "Used By" names the params and, after the scan, the time acts and maps that use a known effect.
