# script-text-ui: the page of the Text Editor

`ed-text/src/ui` and `ui/src/editors/text/ui`: views with the containers, their files, the entries of a file and the texts of an entry,
and the tools Edit History and Entry Creator. C#: `TextEditorScreen.cs`, `Framework/`, `GUI/` and two of the `Tools/` of the Text Editor.
What the edits do is in [script-text-core](script-text-core.md).

## Where

- `views`: `TextViews`, a part of the project. A view has a container, a file, the selected entries with an active one, and a search for
  each list. Its history is `HistoryId { editor: "text", view }`. Links and what an undo shows go through it.
- `listing`: which entries a view lists. Whatever works on "the selected entries" asks it.
- `lists`, `panels`: what the page asks for. `selection`, `clipboard`, `creator`: edits of the selected entries, copying, series.
- The page: `panels.ts` registers it, `shared.svelte.ts` has what all panels of a view share, `menus.ts` the menus, `markup.ts` the colours
  and the warnings of the markup. `Sections.svelte` is a list with headings that can be folded, for containers and files.

## Commands and lists

| Name | What it is |
|---|---|
| `text/view-entries` | List, with `{ view }`. Selecting in it changes the view. Cells: ID, text, and the game's text of a modified entry |
| `text/views`, `text/view` | The open views; all that a view shows |
| `text/view/containers`, `text/view/files` | The two short lists as a whole, as the search and the settings leave them |
| `text/view/{open,close,activate,search,select-container,select-file,select-near,find}` | Changes of the views |
| `text/view/open-container` | A task: reads the container that a view shows, then follows the link that waited for it |
| `text/view/reference`, `text/languages` | The text beside each text, from the game or another language; the languages to choose from |
| `text/view/status-version` | Changes when the colour of a container may have. The list asks every two seconds |
| `text/selection/{associated,duplicate,duplicate-by,delete,edit,revert}`, `text/deleted/restore` | For the selected entries |
| `text/selection/{text,copy}`, `text/copied`, `text/paste` | What was copied is there for every view and every open project |
| `text/creator`, `text/creator/templates`, `text/creator/create` | The Entry Creator |

Other editors open an entry with `text/select/<language>/<container>/<file>/<ID>`. When the container doesn't have it, those of the DLCs
are tried.

## Different on purpose

- Only what the list shows counts as selected. C# also deletes and duplicates selected entries that a search hides.
- Create (Insert) opens the tool instead of a dialog with the same fields. Restoring works on several selected entries.
- An ID that is taken is shown at its field, those of a series in the tool. C# only writes them to the log.
- Without "Truncate Name" the lines of a text are joined with `⏎` in one row. Fields have the direction of their text.
- A file that the program doesn't know is under "Unsorted" also in the grouped list, where C# leaves it out. Headings without a match are
  gone while searching. The first file that is shown is the first in the list.
- A link that finds nothing says so. An edit makes at most 100,000 new entries at once.
- Undo All asks first.

## Left to others

- Export, import, search and replace in all files, language sync, coverage, data transfer, dumper: [script-text-tools](script-text-tools.md).
- Merge: script-text-merge. Texts in the running game: script-text-reloader.

## Tests

`cargo test -p ed-text --test ui`, `pnpm vitest run src/editors/text` and `e2e/script-text-ui.spec.ts`, which goes from opening a project to
the saved file with `tests/fixtures/ui_project`. The files in it are made up, by `UPDATE_FIXTURES=1 cargo test -p ed-text --test ui`.
Nothing was compared with the running C# program.

## To check with real files

- In a project of Elden Ring: a name, its summary and its description are changed together, saved, and the game shows them.
- Arabic text: the caret and the selection go where they should, with and without tags.
- "Go to Text" from a param row opens the right entry, also when its container wasn't read before.
