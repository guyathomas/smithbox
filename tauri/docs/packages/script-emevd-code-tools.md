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
