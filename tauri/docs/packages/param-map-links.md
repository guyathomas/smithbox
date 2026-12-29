# param-map-links: from params to maps and models

Crate `ed-map`, module `param_links`, and `ui/src/editors/param/map_links/`. Rows and fields that are about an object or a model of a map get a button that
goes there. For Nightreign the field panel also shows the random slots of a row and where a row puts something in the maps, and the tool Map Pattern shows the
rows of a whole pattern. C#: `ParamMapReferences`, `RandomAppearPanel`, `MapPlacementPanel`, `PlacementUsersList`, `MapPatternLinks`, `MapPatternTool`.

## Where

- `places`: which map, object or model a row names, for every game. One table for the item lots in place of a function for each game.
- `buttons`: `MapButtons`, which puts the buttons below the ID and below the fields with a model. The page draws them with the part `param/map-link`.
- `treasures` looks for an item lot in the open map, including unsaved edits. For a closed map it caches one parsed
  treasure list and reuses it only when the current project file bytes, game, map and read options still match.
- `slots`: the 100 slots of a row of `RandomAppearParam`, and the row with the other half. `placement`: what the Map Placement panel says.
- `patterns`: the rows of a pattern of Nightreign over the `LotResult…` params, and their copy.
- The page: `sections.svelte.ts` keeps which sections are open, `scan.ts` has the one search over all maps, `places.ts` goes to the maps.

## Commands

| Command | What it does |
|---|---|
| `map/treasure/find` | A task: the part that holds the treasure of an item lot, or nothing |
| `map/random-appear`, `map/random-appear/is-taken` | The slots of the active row, and whether an ID is in use |
| `map/random-appear/change`, `map/random-appear/add-other-half` | Sets slots, or adds the row with the other half |
| `map/placement` | Where the active row puts something |
| `map/patterns`, `map/pattern`, `map/pattern/clone` | The patterns, the rows of one, and a copy of it in one step |

The objects that use a row come from `map/session-parts/scan`, and the region of an attach point from `map/attach-point/find` (`placement_rules`).

## What to know

- The buttons follow the settings Map Link and Model Link of the field list. A button is only there when the Map Editor or the Model Editor is on.
- The treasure button appears after the lookup. Document changes and map loads invalidate it. A click checks again
  in case another program replaced the file. The task rechecks the row and any newly opened map after file I/O.
- Some maps have no file. A missing file from `files.fs().try_read(..)` means there is no treasure to show.
- A link such as `map/select/<map>/<name>/Part` keeps slashes in the name and selects only a part. This also
  distinguishes a treasure holder from a region or event with the same name.
- The link `sessionpreview/<map>/<variation>` loads the map and previews the variation.

## Different on purpose

- Item lots of the legacy dungeons `m10` and `m20` of Elden Ring lead to their map. C# takes them for tiles of the world and finds nothing.
- Bullets with an asset of four digits lead to the right model.
- The button for a buddy stone follows the setting Map Link too.
- The panels of a row stand above the fields and can be closed.
- The region of an attach point is shown without a search when its maps were read before.

## Tests

`cargo test -p ed-map --test param_links`, `pnpm vitest run src/editors/param/map_links` and `e2e/param-map-links.spec.ts`, on made-up params and maps. The C#
decides and draws in one go, so nothing was compared with it: the tests follow its rules. No file of a real game was used.

## To verify by hand

G84 in [the list](../PROGRESS/to-verify.md).
