# script-gparam-ui: the page of the GPARAM Editor

`ed-gparam/src/ui` and `ui/src/editors/gparam`: views with four lists, files, groups, fields and values. Values are edited in their
list. C#: `GparamEditorScreen.cs`, `Framework/` and `GUI/` of the GPARAM Editor, without the viewport. What the edits do is in
[script-gparam-core](script-gparam-core.md).

The file list remembers whether to truncate long aliases. Hiding aliases disables the truncation control and keeps the previous choice.

## Where

- `views`: `GparamViews`, a part of the project. A view has a file, a group, a field, the selected values, a search for each list
  and the offset of Duplicate. Its history is `HistoryId { editor: "gparam", view }`. After an import
  or a reload its group and field are found again by their keys.
- `lists`, `provider`, `panels`, `commands`: what the page asks for. `values`: how a value is shown and edited.
- `gparam_core/copying.rs`: Copy As and Delete of files.
- The page: `Panel` registrations in `panels.ts`, what all panels of a view share in `shared.svelte.ts`, the menus in `menus.ts`.

## Commands and lists

| Name | What it is |
|---|---|
| `gparam/files`, `gparam/groups`, `gparam/fields`, `gparam/values` | Lists, with `{ view }`. Selecting in one changes the view |
| `gparam/value` | Property provider: `ID`, `TimeOfDay` and `Value` of one row. Edits, steps and drags go through `props/*` |
| `gparam/views`, `gparam/view` | The open views; all that a view shows |
| `gparam/view/{open,close,activate,search,duplicate-offset}` | Changes of the views |
| `gparam/view/open-file` | A task: reads the file that a view shows |
| `gparam/file/copy-as`, `gparam/file/delete` | Tasks. Deleting works on files of the project only; one that the game has too is read again from there |
| `gparam/groups/missing`, `gparam/fields/missing`, `.../add`, `.../delete` | What the annotations have and the file doesn't; adding all or some of it |
| `gparam/values/{add-first,duplicate,delete}` | Edits of the selected values |
| `gparam/field/info`, `gparam/value/text` | Type, description and options of the field; a value as text for the clipboard |
| `gparam/files/status-version` | Changes when the colour of a file in the list may have. The list asks every two seconds |

Other editors open a file with `gparam/view/<file>[/<group key>[/<field key>[/<value id>]]]`.

## Different on purpose

- A value that can't be read stays in its field with the reason below; C# ignores it.
- Names of maps in the list of files are always cut where the panel ends. The setting for that does nothing.
- Values have no colour for what differs from the game, as in C#. Files, groups and fields have.
- When a panel is too narrow for a colour or vector, the list of values scrolls sideways.

## Related tools

- The search in all files, Mass Edit and its targets in the menus: [script-gparam-search-massedit](script-gparam-search-massedit.md).
- Copy, paste, import and export of groups, fields and values: [script-gparam-transfer](script-gparam-transfer.md).
- [Viewport Preview](script-gparam-viewport.md) displays the selected GPARAM on a map. The field list menu
  can enable tooltip notes on groups and fields used by the renderer.

## Tests

`cargo test -p ed-gparam --test ui`, `pnpm vitest run src/editors/gparam` and `e2e/script-gparam-ui.spec.ts`, which goes from opening a
project to the saved file with `tests/fixtures/ui_project`. The files in it are made up, by `UPDATE_FIXTURES=1 cargo test -p ed-gparam
--test ui`. Nothing was compared with the running C# program.

## To check with real files

- In a project of Sekiro or Elden Ring: names and descriptions are there, a changed colour is saved, and the game shows it.
- Bloodborne: files that are in a `gparambnd` are in the list once the menu of the list says so, and save into their binder.
- Copy As makes a file that the C# program opens.
