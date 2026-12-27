# maptools-actions-selection: selecting many objects, groups of them, and the grid

Crate `ed-maptools`, module `selection`, and `ui/src/editors/map/selection/`: the tools Selection and Selection Groups, and what the menu
of an object does with the whole selection. C#: `Tools/Selection/*`, `Tools/Actions/{AdjustToGrid,EntityInfo,EntityRename}Action.cs`.

## Where

- `select.rs`: objects like the selected ones, by conditions, and what belongs to a collision. `grid.rs`: puts objects on a grid.
  `groups.rs`: the groups. `names.rs`: the developers' names for the objects of Armored Core VI.
- `actions.ts` has the menu entries and the keys, which `Contents.svelte` takes. `Selection.svelte` and `Groups.svelte` are the tools,
  `MatchingDialog.svelte` and `GridDialog.svelte` the two windows. `state.svelte.ts` keeps the inputs of each view.

## Lists and commands

| Name | What it does |
|---|---|
| `map/selection/about`, `map/selection/names` | What can be done with the selection; its names for the clipboard |
| `map/selection/like`, `map/selection/matching`, `map/selection/problems` | Selects by type, model, layer or conditions; what is wrong with a condition |
| `map/selection/add-partners` | From a collision to its parts, and back |
| `map/selection/adjust-to-grid` | Moves the selection to a grid of the settings |
| `map/groups` | The groups of the shown map. A click picks one |
| `map/groups/state`, `create`, `deselect`, `rename`, `delete`, `change-objects`, `select`, `show` | The picked group, and its changes |
| `map/names/available`, `map/names/describe` (task) | The developers' names |

## For other packages

- `perView` of `ui/src/editors/map/ui/per-view.ts` keeps something for each view of the maps, and drops it with the view.
- `problemText` and `searchHelp` of `ui/search-texts.ts` are for every field that takes the search of Map Contents.
- `deleteObjects` says whether the objects are gone.

## Different on purpose

- The key for "Cycle Selected Grid" goes to the next grid, as its text says. In C# it moves the selection.
- The tool says how many objects it selected.
- "Delete Group and Objects" keeps the group when the user leaves the question about references.
- The developers' names are in the menu of the map, only where there are any, and go to the map that is shown.
- The key of an action that has none isn't shown as "Unknown".

## Left for others

- Box Selection, and framing what a group selects: map-scene. Pull to Camera: maptools-transform.

## Tests

`cargo test -p ed-maptools --test selection`, `pnpm vitest run src/editors/map/selection`, and `e2e/map-selection.spec.ts`. The grid is compared with the C#
(`parity-app/Generators/MaptoolsActionsSelection.cs`): the same bits for 200 cases.

## To check with real files

G89 in [what is to verify](../PROGRESS/to-verify.md).
