# map-placement-rules: where the games put maps and what is in them

Crate `ed-map`, module `placement_rules`. Elden Ring and Nightreign: where a map is in the world. Elden Ring: which tiles cover each other, and which maps
a collision connects to. Nightreign: which parts a session has, and where its patterns put the small bases. It has no window. C#:
`MapConnections_ER`, `ConnectCollisions`, `NrPlacementFilter`, `NrPlacementIndex`, `NrAttachPointLocator`, `NrSmallBasePlacement`, and the offsets of
maps in its renderer.

## Where

- `tiles`: names of maps as numbers, `WorldTiles` (`WorldMapLegacyConvParam`), `place_in_world`.
- `related`: the larger and smaller tiles of a tile of Elden Ring.
- `connects`: connect collisions: names of their targets, the limits of the game, making one, moving it back to its collision, ways back from a map.
- `variations`: `Appearance`, whether a part is there in a variation and with a drawn slot (`RandomAppearParam`), and how often a base has one.
- `index`: `SessionParts`, all parts of the project's maps that not every session has.
- `sites`: the rows of `LotResultSmallBaseAndSpot` with their regions and bases, by region, base or pattern.
- `attach_points`: the region of a row of `SmallBaseAndSpotAttachPoint`, searched in the tiles that can have it.
- `small_bases`: shows a small base at a region.
- `PlacementRules` in `mod.rs` is the part of the project that keeps all this. It comes and goes with the Map Editor.

## Commands

| Command | What it does |
|---|---|
| `map/related`, `map/load-related` | The tiles of other sizes; loads those that aren't open |
| `map/connect/problem` | Why a collision can't connect to a map, or null |
| `map/connect/create`, `map/connect/fit` | Steps: a new connect; the model and place of the collision for its connects |
| `map/session-parts/scan` | Task: reads all maps. Open ones count as they are in the editor |
| `map/session-parts`, `map/session-parts/count` | What the last scan found. Null before the first |
| `map/pattern-sites` | The sites of a region, base or pattern. Null without the params |
| `map/attach-point/find` | Task: the region of a row, by its unique id |
| `map/small-base/{show, reset}`, `map/small-bases` | Puts a base at a region, loading both maps if needed; back to its origin; those that are shown |

The link `placebase/<base>/<map>/<region>` does the same as `map/small-base/show`.

## For other packages

- A map gets its place when it is loaded, by `MapSession::place`: no step, and nothing is unsaved.
- `connects::ways_back` needs the bounds of collisions from the caller, so it has no command. Who has the collision meshes calls it.
- The link `sessionpreview` only loads the map. Showing the variation belongs to the visibility tools, `maptools-visibility-overlays`, which use `Appearance::is_there`.
- `is_there` takes a table of `RandomAppearParam`. Make it once for a map with `RandomAppear::of`.

## Different on purpose

- Offsets come from the params as they are when a map is loaded. C# keeps those it read first until it is closed.
- Maps are placed also when rendering is off.
- The index is ordered by map. C# has the open maps first.
- The regions of a map that was open are read again. C# keeps those it read first.
- A small base that waits for its maps is given up when one of them can't be loaded. C# tries again for two minutes.
- The connections by wildcards in `GetRelatedMaps` aren't ported, as nothing in C# asks for them.

## Compared with C#

Generator: `parity-app/Generators/MapPlacementRules.cs`, with made-up params and maps. Places of maps of both games beside other open maps, bit for bit;
related tiles; connects, their limits and new ones; parts of a session with every variation and several slots; sites; regions; bases at turned regions.

## To check with real files

- ER: load `m60_42_36_00` with `m10_00_00_00` or another legacy dungeon. They fit together as in the C# program.
- ER: a connect made here lets the game load the other map.
- NR: a small base shown at a pattern's region stands where the game puts it, at the same height.
- NR: the scan of all maps finds as many parts as the C# program.
