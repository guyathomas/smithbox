# maptools-world-map: the world map and map information

Crate `ed-maptools`, module `world_map`, and `ui/src/editors/map/world-map/`: the panel Map Information of the Map Editor for Elden Ring and
Nightreign, with the modes World Map and Map Information Editor.
C#: `World Map/{WorldMapTool,WorldMapLayout,WorldMapTileSet}.cs`, `World Map/Map Info/*`.

## Where

- `layout.rs`: where each map is on the image of the world map.
- `images.rs`: which files hold the tiles of the images (`menu/71_maptile*`), and their pictures.
- `info/tile.rs`: a `.mapinfotexbnd`, with a pixel for each 4 m in four layers.
- `info/paint.rs`: brush strokes and fills across tiles. `info/palette.rs`: the rows of the layer's param with their colours.
- `info/mod.rs`: the open files, saving, and the commands `map/map-info/*`. `mod.rs` has `map/world-map/*`.
- UI: `state.svelte.ts` (what is open and shown), `squares.svelte.ts` (the pictures and layers that are drawn), `Canvas.svelte` (the image and
  the pointer), `MapsPanel.svelte` and `InfoPanel.svelte` (the column of each mode).

## For other packages

- `FileSystem::try_read_part` reads a part of a file, also out of the game's encrypted archives, without the rest of it.
- `definePanels` takes `games`: the panel is only in the View menu of these. `shell.gameOf(project)` gives the game.
- `list_files::store::replace` makes one step out of new versions of several files.

## Different on purpose

- Map information is the same in all views and has a history of its own, which the panel's Undo and Redo and its shortcuts use.
- Tiles that were undone back to what is in the file are no longer unsaved. Reload asks first when something is unsaved.
- A stroke is sent and is one step when the button is let go. Until then the page draws it.
- Pixels of map information aren't blurred when they are enlarged.
- The switch for the underground is only there where the image has one.
- A right-click where no map is leaves the picked maps as they are.
- WorldMapLayoutTool isn't ported: a developer's tool, for layouts that nothing reads.

## Tested

`tests/world_map.rs`: places of the maps, strokes and fills byte for byte, colours and which files are read against the C# code
(`parity-app/Generators/MaptoolsWorldMap.cs`). `world-map.test.ts` tests the page, `e2e/map-world-map.spec.ts` the image, picking maps,
painting, Undo and saving in a made-up project.

## To check with real files

G93 in [what is to verify](../PROGRESS/to-verify.md).
