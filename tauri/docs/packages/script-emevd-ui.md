# script-emevd-ui: the page of the EMEVD Editor

`ed-emevd/src/ui` and `ui/src/editors/emevd/ui`: views with the event files, the events of a file, an event as blocks and the properties of
what is selected. C#: `EmevdEditorScreen.cs`, `GUI/`, `Framework/EmevdSelection.cs` and `EmevdViewHandler.cs`. What the edits do is in
[script-emevd-core](script-emevd-core.md).

## Where

- `views`: `EmevdViews`, a part of the project. A view has a file, an event, the selected lines with an active one, the collapsed blocks, the
  way back, and a search for each list. Its history is `HistoryId { editor: "emevd", view }`. Links and what an undo shows go through it.
- `lists`: the files and events. `script_view`: the blocks. `details`: a line or an event in the properties. `selection`: edits of the
  selected lines. `roles`: what an argument refers to, with its link. `picker`: the values to choose from.
- The page: `panels.ts` registers it, `shared.svelte.ts` has what all panels of a view share, `menus.ts` the menus, `format.ts` the colours and
  what is worked out from the rows of an event. `Script.svelte` places the blocks and has the mouse, the keys and the comments; `Block.svelte`
  is one of them. `ArgFields.svelte` edits an argument, in the properties and in the box over a block.

## Commands and lists

| Name | What it is |
|---|---|
| `emevd/view-files` | List, with `{ view }`. Cells: name, alias, "3 events", why it can't be read, `*` when unsaved |
| `emevd/view-events` | List, with `{ view }`. Cells: ID, alias or the game's name, "(10)", comment, alias alone, the game's name alone |
| `emevd/views`, `emevd/view` | The open views; all that a view shows |
| `emevd/view/script` | The event as blocks, nested or one after the other, with what the search leaves |
| `emevd/view/{open,close,activate,search,select-file,select-event,select-line,select-lines,jump,back,collapse,follow}` | Changes of the views |
| `emevd/view/{open-file,read-map}` | Tasks: read the file that a view shows, and the names of the entities of its map |
| `emevd/line`, `emevd/event/details` | For the properties |
| `emevd/choices`, `emevd/pick` | The values for an argument, and one of them. A map can be in several arguments |
| `emevd/selection/{can-wrap,copy,cut,paste,insert,delete,duplicate,step,wrap}` | For the selected lines. What was copied is there for every view |

A row of `emevd/view/script` has the position of its line in the event, and so have the brackets and matches. Everything else names lines by
their id.

Other editors open an event with `emevd/select/<file>[/<event ID>[/<line>]]`.

For others: `$lib/shell` has `settingsOf`, settings that follow what is set elsewhere. `PickValue` of `$lib/references` also takes `read` for
values that no `Link` names.

## Different on purpose

- What is typed and refused stays in its field, with the reason under it. C# only writes it to the log.
- The ID in a dialog is checked while typing.
- A link to a file or an event that isn't there says so.
- The key of an instruction without a layout is there once, not twice.
- The files and events have a button for what differs from the game's, as the other editors have.
- An else part is edited as the line of its jump, in the properties. It shows no values.

## Left to others

- Search and `emevd/search/<value>`, used by, mass edit, palette with dragging into the blocks, templates, problems and the Code window:
  script-emevd-code-tools. Merge: script-emevd-merge.
- The mark of an event flag that isn't allocated: core-event-flags.

## Tests

`cargo test -p ed-emevd --test ui`, `pnpm vitest run src/editors/emevd` and `e2e/script-emevd-ui.spec.ts`, which goes from opening a project to
the saved file with `tests/fixtures/ui_project`. The files in it are made up, by `UPDATE_FIXTURES=1 cargo test -p ed-emevd --test ui`.
Picking param rows and texts isn't tested, as nothing loads params or texts there. Nothing was compared with the running C# program.

## To check with real files

- A long event of Elden Ring scrolls without gaps, and nested blocks look as in the C# program.
- In Dark Souls II, "MustSub Events In Place" shows what the calls do, and a value that is changed there arrives in the call.
- An argument that is a param row, a text or an entity shows its name, leads there, and can be picked from the list.
- An edited event is saved, and the game runs it.
