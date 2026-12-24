# script-gparam-search-massedit: search in all files, and Mass Edit

`ed-gparam/src/search_massedit` and `ui/src/editors/gparam/search_massedit`: two tools of the GPARAM Editor. The search finds files,
groups, fields and values in the file of the view or in all files. Mass Edit finds values, fields or groups and changes, copies or
deletes them all at once, with every change listed before it is made. C#: `Tools/Search/`, `Tools/MassEdit/` and `Utils/` of the
GPARAM Editor.

## Where

- `query`: the inputs, and how a text or a number meets them. `run`: looks through the files. `target`: from a match to the row it is
  now. A match that is gone is left out of an edit and counted (`stale`).
- `search`, `mass_edit`: what a view found last, the tasks and the lists. `plan`: what the steps do to each value.
- `sb_core::matching`: comparing texts and numbers as .NET does. The queries of maps (`sb_maps::query_core`) use it too.
- The page: `state.svelte.ts` keeps the inputs of each view as long as it is open. `targets.ts` has the menu entries of the lists
  that fill a search.
- `$lib/shell` has `Job` now, a task that a new one takes the place of. It was in the finders of the Param Editor.

## Commands and lists

| Name | What it is |
|---|---|
| `gparam/search/run` | Task: `{ view, mode, scope, query }`. Finds 10,000 results at most. When it is stopped, what it found stays |
| `gparam/search/{state,shown,clear}` | The last search of a view in one mode, how many a filter leaves, forgetting it |
| `gparam/mass-edit/{find,apply,delete}` | Tasks. The last two are one step of undo of the view, also across files |
| `gparam/mass-edit/plan` | What an edit would do. `apply` takes the id of that plan, so only what was shown is done |
| `gparam/mass-edit/{state,shown,clear}` | As for the search |
| `gparam/search`, `gparam/mass-edit/matches`, `gparam/mass-edit/changes` | Lists. Selecting a row shows it in the view, which opens its file |

## Different on purpose

- Results are shown when the search ends, not while it runs.
- Large and small numbers are written out, as the list of values does. C# writes them with an exponent.
- A step for the time of day leaves out the values of files without times, with the reason. In C# it does nothing, without a word.
- Leaving a field of the search after a change starts it, as Enter does.
- Scopes that a target can't have aren't offered: C# lists them and then finds nothing.
- Toggle isn't offered for IDs and times.

## Tests

`cargo test -p ed-gparam --test search_massedit` compares 250 searches and 250 mass edits in made-up files with what the C# classes
do (`parity-app/Generators/ScriptGparamSearchMassedit.cs`). `pnpm vitest run src/editors/gparam` and
`e2e/script-gparam-search-massedit.spec.ts` are about the page.

## To check with real files

- A search in all files of Elden Ring or Sekiro: how long it takes, and that the same search in C# has as many results.
- A mass edit across files, then Save All: the C# program opens the files, and the game shows the change.
