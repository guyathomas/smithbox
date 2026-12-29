# map-shell-ui, map-list-ui, map-content-ui: the page of the Map Editor

Crate `ed-map`, module `page`, and `ui/src/editors/map/ui/`. The list of maps, the contents of the map a view shows, the check before a save and the
history. C#: `MapEditorScreen`, `MapEditorView`, `MapListView`, `MapTargetPicker`, `MapSaveCheckWindow`, `MapContentView`, `MapEntityTypeCache`,
`MapShortcuts`, `MapListFilterTool`, `PinnedMapStore`, `MapHistoryTool`. The [viewport](map-scene.md), [properties](map-properties-ui.md) and [Map Data](map-data-ui.md) share the view's selection.

## Where

- Rust `page`: `maps` is the list, `contents` the tree, `asks` the smaller questions of the page, `stored` the pins and the filters of a project.
  `Page` has what each view has open and chosen. It follows the views of the session.
- `panels.ts` registers the editor views, their panels, the check before a save and the History tool.
- `shared.svelte.ts` is what the panels share: settings, selection, what was copied, which object the tree has to show.
- `actions.ts` are the steps of a selection, with their questions. `menus.ts` has the entries of all menus. `files.ts` saves and unloads.
- `SaveCheck.svelte` is a floating window, and `save-check.svelte.ts` runs the check. `ToMap.svelte` asks for the map to copy or move to.

## Lists and commands

| Name | What it does |
|---|---|
| `map/list` | The maps: open ones, pinned ones, then those the search and the filter leave |
| `map/list/info`, `map/list/chosen` | What the list leaves out and what is loading; what the menu of the chosen maps can do |
| `map/list/load`, `map/list/pin`, `map/list/clear-pins` | Loads or pins the chosen maps |
| `map/list/filters`, `map/list/save-filter`, `map/list/delete-filter` | The user's filters |
| `map/contents` | The tree: map, kinds, types, objects. Or the objects alone, with `flat` |
| `map/contents/info`, `map/contents/group`, `map/contents/fold`, `map/contents/reveal`, `map/contents/set-visible` | About the tree |
| `map/to-save`, `map/selection`, `map/light-files`, `map/history/maps` | What the check has to look at, what is selected, where lights can go, which maps a step changed |

## What to know

- A failed save has a number, `SaveError.attempt`, which only a save has that the user started. The dialog about a missing name opens once for each.
- `Edit::docs_of_steps` says which documents a step changed.
- The menu of a list may be a promise (`VirtualList`). It opens once that is there, unless the user went on meanwhile.
- `defineViews` with a `close` that fails with `Cancelled` keeps the view.
- `MapEditor_Map_List_Enable_Load_on_Double_Click` is off from the start, as in C#: maps are loaded from their menu.
- The pins and the filters are in the files of the C#, `.smithbox/MSB/Pinned Maps.json` and `Map List Filters.json`.
- Rust tools can store state in `session::ViewData`. The UI equivalent is `ui/per-view.ts`. Both clear the old state when a view closes so a reused view number starts fresh.
- Use `page::tell` or `page::tell_all` to refresh lists after a tool changes what the view shows. The contents tree and the selection dialog share messages in `ui/search-texts.ts`.
- `actions::change_groups` applies an edit to the selection groups of one open map. The C# tool writes groups immediately. Here the edit and any renames share the map's undo history. Saving the map writes its groups to `.smithbox/MSB/Map Groups.json` and preserves the other maps' saved groups. Closing without saving rolls back the pending changes.

## Different on purpose

- The row of a map is open from the start, and empty light files are shown.
- A name of the community that is missing falls back to the object's own name.
- A double click loads the map under it. Several maps are loaded with Enter or from the menu.
- Filters are made in a dialog, need a name, and are deleted after a question. Patterns that can't be read are named above the list.
- The question about a missing name only comes after a save that the user started.
- Duplicate to Map and Move to Map open a dialog, where the C# has a menu with the open maps.

## Tests

`cargo test -p ed-map --test page --test session`, `pnpm vitest run src/editors/map` and `e2e/map-ui.spec.ts`, on made-up maps. The C# decides and draws in
one go, so nothing was compared with it: the tests follow its rules. No file of a real game was used.

## To verify by hand

See G85 for the panels and G72, G89 and G102 for names, groups and selection in [the verification list](../PROGRESS/to-verify.md).
