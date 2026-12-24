# script-emevd-code-tools: the tools of the EMEVD Editor

`ed-emevd/src/tools` and `ui/src/editors/emevd/tools`. C#: `EMEVD Editor/Tools`, `Framework/EmevdTemplate*.cs`, `Framework/EmevdCode*.cs`
and `GUI/EmevdCode*.cs`. The rules (what a search finds, what a mass edit changes, the checks) are in `emevd_core`, by script-emevd-core.

## Tools

| Tool | Where |
|---|---|
| Search | `search.rs`. Lines with a value, of an instruction, or both |
| Mass Edit | `mass_edit.rs`. A preview to choose from, then one step |
| Used By | `callers.rs`. An event of a map is looked for in its file at once, a shared one in all files on request |
| Palette | `Palette.svelte` alone, from `emevd/catalog`. A drag ends in `Script.svelte` |
| Problems | `problems.rs`. The checks run again when anything in the project changed |
| Event Flags | `EventFlagTool` of core-event-flags, with the search |

What a view found stays in the project until the view closes (`OfTools`), and what is typed in the page (`formsOf`). A search takes a `run`
number, so that a list never shows the rows of another.

## Commands and lists

| Name | What it is |
|---|---|
| `emevd/search/run` | A task: `{ view, query }`. Null when there is nothing to look for |
| `emevd/search/{state,clear}` | What was found last |
| `emevd/search/{asked,take}` | What a link wants searched. The page of the active view takes it and starts the task |
| `emevd/callers`, `emevd/callers/find` | Who starts the event of a view, and the task that looks through all files |
| `emevd/mass-edit/{preview,state,include,clear,apply}` | `preview` is a task. `apply` leaves alone what was edited since |
| `emevd/problems` | How many there are, by kind |
| `emevd/{search,callers,mass-edit}` | Lists, with `{ view, run }` |
| `emevd/problems` | List, with `{ view, filter, exact }` |

Other editors search all event files for a number with the link `emevd/search/<value>`.

## Templates

`templates/build.rs` makes a template from lines or an event, `fill.rs` fills it, `mod.rs` has the commands. Those of the game are
`Assets/EMEVD/Templates`, the project's own are in its folder and shared with the C# program.

| Name | What it is |
|---|---|
| `emevd/templates`, `emevd/templates/load` | All of them, and the task that reads them again |
| `emevd/templates/filled`, `emevd/templates/last-id` | What a filled template gives, and the ID that its last event gets |
| `emevd/templates/{insert-lines,insert-events}` | Edits: into the event of the view, or as events of their own |
| `emevd/templates/{check-name,save,archive}` | Saving lines or an event, and moving a template to the project's `.backup` |

## Code window

`tools/code` knows the language, `Code.svelte` shows it with the editor of core-code-editor, `language.ts` colours it.

| File | What it is |
|---|---|
| `names.rs` | What instructions and values are called |
| `write.rs`, `read.rs` | An event file as text, and back, with the first mistake or the warnings |
| `lines.rs` | Which lines of an event are still the same after an edit |
| `hover.rs` | What an instruction, a value or a parameter is |

| Name | What it is |
|---|---|
| `emevd/code/text` | The file of a view, with the lines that its events and instructions are in. `inexact`: it can't be edited as a script |
| `emevd/code/apply` | All of a text or nothing, as one step. Typed over a file that has changed since: a conflict, and the text stays in the editor |
| `emevd/code/write-comments` | A task, after an answer with `has_new_comments` |
| `emevd/code/{select,follow}` | What the caret is in, and the event that Ctrl+click asks for |
| `emevd/code/{words,hover}` | Suggestions and explanations |

## Different on purpose

- A search that is cancelled keeps nothing. "Apply" of the mass edit is off while the form has changed since the preview.
- NaN and Infinity are refused in templates and scripts: C# reads the words, but no game file has them on purpose.
- An archived template goes to `.backup` of the project; C# deletes it.
- After an edit of a script the lines that stayed are still the same ones: they stay selected and keep their comments. C# makes all lines of
  a changed event anew.
- A script typed over a file that was changed elsewhere is refused. C# writes over the change.
- The link from a flag to the talk scripts that use it comes with script-esd-ui.

## Tests

- `tests/code.rs` and `tests/templates.rs` compare with C# (`parity-app/Generators/ScriptEmevdCode.cs`, `ScriptEmevdTemplates.cs`): names,
  texts, what is read back, and 24 changed scripts for each made-up file. For more: `EMEVD_EDITS=1200 EMEVD_SEED=2` for the generator. Four
  such runs, each of 1200 changed scripts for each file, showed no difference.
- `tests/tools.rs`, `ui/src/editors/emevd/tools/*.test.ts`, `ui/e2e/script-emevd-code-tools.spec.ts`

## For the maintainer to check

1. With an installed game, open some event files in the Code window: none says that it can't be shown exactly.
2. Change a value, add a line and an event there, click elsewhere and undo once. Save, and see the change in the C# program and in the game.
3. Fill a template of the game, insert it as an event and undo it. Save lines as a template and use it in the C# program.
4. Search a flag in all files, replace it with the mass edit, and look at "Used By" of an event in `common_func`.
