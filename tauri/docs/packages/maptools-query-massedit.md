# maptools-query-massedit: finding map objects, and changing many at once

Crate `ed-maptools`, module `query`, and `ui/src/editors/map/query/`: the tools Search and Mass Edit of the Map Editor. C#:
`Tools/Search/MsbSearchTool.cs`, `Tools/Query/*`, `Tools/Mass Edit/*`. The engine is `sb_maps::query_core`. Built like
visual-model-search-massedit.

## Where

- `scope.rs`: which maps are looked through, and why there may be none. `plan.rs`: the fields that can be set, and what the steps do.
- `search.rs`: the tool Search. `mass_edit.rs`: the tool Mass Edit. `rows.rs`: what their four lists have in common.
- `SearchTool.svelte`, `Search.svelte`, `MassEdit.svelte`, `Find.svelte` and `Edit.svelte` are the tools, `FieldInput.svelte` is a field with
  the button that picks one of the selected object. `state.svelte.ts` keeps the inputs of each view, `find.ts` starts a search from elsewhere.

## Lists and commands

| Name | What it does |
|---|---|
| `map/query/unavailable`, `map/query/fields` | Why nothing can be looked through; the fields of the selected object |
| `map/search/run` (task), `map/search/state`, `map/search/clear`, `map/search/text` | A search in the loaded maps or in all, its state, and the results as text |
| `map/search` | The results. A click selects the object, or loads its map first |
| `map/mass-edit/find` (task), `map/mass-edit/state`, `map/mass-edit/clear` | What an edit is for |
| `map/mass-edit/plan` | Works out the changes without making them |
| `map/mass-edit/apply`, `map/mass-edit/delete` (tasks) | Apply a reviewed plan or delete the matches. Pass the exact `unloaded` list shown in the confirmation. An empty list allows only undoable changes. |
| `map/mass-edit/matches`, `map/mass-edit/changes`, `map/mass-edit/skips` | What was found, what changes, and what is left out for one reason |

## For other packages

- `ed_map::session::ViewData` keeps something for each view of the Map Editor, and drops it with the view.
- `MapWriteClaim` keeps closed maps from being loaded while the task writes their files. Both mass edit tools check
  the approved file list before claiming it. A map closed while the task runs is skipped if it was outside that list.
- `searchValue`, `searchField` and `searchMaps` of `find.ts` open the tool with something filled in.
- Clicking a Search or Mass Edit result, or following `propsearch` with `selectFirstResult`, reveals the object in
  Map Contents and requests camera framing in its owning view. For live results the object ID distinguishes
  same-named entries, including when highlighting the selected result. A closed map loads before the jump.
- `World::with` of the tests of `ed-map` takes the commands of another crate.

## Different on purpose

- The results are listed when the search is done or stopped, not one by one.
- A map that is being loaded can't be mass edited, and one that is being written can't be loaded. C# doesn't look at that.
- "Search" in the menu of a field looks through all loaded maps when the view shows none. It isn't there for a list.
- Several maps can be added to the map filter at once, and none is in it twice.
- Deleting always asks, and names the maps that aren't loaded.
- Both tools recheck the map, view, object ID, type, name and proposed fields under the edit lock. A missing live
  object cannot be replaced by a same-name entry in a saved file. A unique saved entry can move within its list.
  For duplicate names, a write also requires the same number of entries of that type and name, the original
  position and matching reviewed fields. Navigating to a result still uses the C# name fallback.

## Tests

`cargo test -p ed-maptools`, `pnpm vitest run src/editors/map/query`, and `e2e/map-query-massedit.spec.ts`: a search in all maps, a jump to
a result, the same value from the menu of a field, an edit of a loaded and two other maps, and undo.
The Rust tests also check repeated jumps to the second of two same-named parts, close maps before and during
a write and rename a live target while a file is being saved.
`cargo test -p sb-maps --test query_core` covers saved duplicates and C# comparisons.

## To check with real files

G88 in [what is to verify](../PROGRESS/to-verify.md).
