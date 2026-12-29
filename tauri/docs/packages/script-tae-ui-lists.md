# script-tae-ui-lists: the page of the Time Act Editor

`ed-tae/src/ui` and `ui/src/editors/tae`: the sources, their time acts and the animations of one, with their menus, and the tools Filters,
Edit History, Search and Character Reloader. C#: `TimeActEditorScreen.cs`, `GUI/TimeActSourceWindow.cs`, `TimeActSelectionWindow.cs`,
`TimeActAnimationSelectionWindow.cs`, `Tools/{TimeActSearchTool,TimeActHistoryTool,TimeActFiltersTool}.cs`. The files are in
[script-tae-data](script-tae-data.md), the views, actions, links and the search in [script-tae-edit](script-tae-edit.md).

## Where

- `ui/lists`: the three lists. `ui/panels`: what is shown beside them, and the checks of a new name or ID while it is typed.
- `ui/animations`: new, duplicated, copied and pasted animations. `Clipboard` has the copied one, for all views of a project.
- `ui/files`: duplicated time acts with their animation files, and time acts and animations from and to files. A task that would replace
  something does nothing and answers with what it asks; the page starts it again with the user's word.
- The page: `ui/panels.ts` registers it, `ui/shared.svelte.ts` has what the panels share, `ui/menus.ts` the menus, `ui/files.ts` the questions of
  imports and exports, `ui/save-check.ts` the question before a save. `tools/state.svelte.ts` keeps the inputs of a search for each view.
- `$lib/shell` got `defineSaveCheck(editor, check)`: asked before Save, Save All and the save at exit, for what the user has to decide first.
  `$lib/kit` got `choose()`, which is `confirm()` with more than one answer.

## Commands and lists

| Name | What it is |
|---|---|
| `tae/sources` | List, with `{ view, kind, filter, exact }`. `lists.rs` names the cells of all three |
| `tae/time-acts`, `tae/animations` | Lists, with `{ view, filter, exact }`, of what the view shows |
| `tae/view/panels` | What the view shows, for menus, warnings and headers |
| `tae/time-act/check-name`, `tae/animation/check-id` | Why a name or an ID can't be used |
| `tae/animation/{create,duplicate,copy,paste}` | Edits. The new one is selected |
| `tae/time-act/duplicate` | Task: a copy in the next free category, with its animation files as one undo step |
| `tae/time-act/{import,export}`, `tae/animation/{import,export}` | Tasks, with the questions as answers |
| `tae/registration` | The link that opens the dialog of the Behavior Editor for a time act or an animation |

`tae/scan` lists sources as it finds them, and its progress makes the page look again. A failed read waits for a different source
or a new link before retrying. The panels share one read per view. When a new `readRequest` arrives during that read, the panels
check whether the link still needs attention before starting another task.

## Different on purpose

- Rename and Change ID are dialogs with a button, as all dialogs here. C# renames in the menu when the field is left.
- Undo All asks first.
- An alias that isn't cut short stays on its line: rows have one height, so "Display and Wrap" doesn't wrap.
- When a file is imported for a time act that exists, its name decides, in any case of letters.
- Saving doesn't stop the editor, so there is no window for it. The task is shown at the bottom.

## Left to others

- The timeline, the event properties and the graph's part of Filters: [script-tae-ui-timeline](script-tae-ui-timeline.md).
- Mass Edit, and "Send to Mass Edit" in the search: [script-tae-massedit-ui](script-tae-massedit-ui.md).
- The viewport, playback, their filters and "Add to Combo": script-tae-playback and script-tae-effects-combo. "Merge from File": script-tae-merge.
- "Edit in Animation Editor" is there once that editor has a page (havok-animation-ui).

## Tests

`cargo test -p ed-tae --test ui`, `pnpm vitest run src/editors/tae` and `e2e/script-tae-ui-lists.spec.ts`, which goes from opening a project to
the saved file with `tests/fixtures/ui_project`. Those files are the ones of `tests/fixtures/tae_data/er.json`; `UPDATE_FIXTURES=1` writes them.
What the actions do was compared with C# in the two packages below this one, and the lists and dialogs only by reading.

## To check with real files

- All characters of Elden Ring are found, and the list can be used meanwhile.
- c0000 opens, its aliases are right, and scrolling through its animations is smooth.
- A time act is duplicated. Its animation files are in the saved binder, and the game plays them.
- An animation file is exported and imported into another character: the question about other types comes when it should.
- A time act is exported, changed with DSAnimStudio, and imported again.
- An animation is registered in the Behavior Editor from its menu, once that has a page.
