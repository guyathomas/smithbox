# World map and map information

The Map Information panel (`map/world`) is available for Elden Ring and Nightreign. Both games support map selection
and loading. Elden Ring also supports painting map information. The panel lives in `ui/src/editors/maptools/world`
and uses the commands in `ed-maptools/src/world`. The C# references are
`World Map/{WorldMapTool,WorldMapLayout,WorldMapTileSet}.cs` and `World Map/Map Info`.

## Images and coordinates

- `layout.rs` places each map on its game's grid. The finest level has one image pixel per metre. A map information
  pixel covers four metres on each axis. Increasing map rows run up the image.
- `tiles.rs` selects the most complete available Elden Ring image for each fragment mask. `FileSystem::try_read_part`
  reads just the selected range of the menu data file, including from game archives. Nightreign underground maps reuse
  surface images in cells without an underground replacement.
- `map/world/image` returns the width and height as two little-endian 32-bit integers followed by RGBA pixels.
  `map/world/plane` returns 65,536 unfiltered layer values. `cache.ts` limits active requests and releases evicted bitmaps.
- `Canvas.svelte` can draw and edit information even if the menu image is missing. The panel remembers the source, camera,
  selection and brush settings for each view. `map/world/at` reports all available layers under the pointer.
  `map/world/find` applies the editor's search syntax to palette names, IDs and field values.

## Editing and saving

`tile.rs` reads the two independently optional bitmaps of a `.mapinfotexbnd` and keeps the binder's other files and
bitmap headers. `paint.rs` applies a stroke or connected fill to private copies of the affected pixel data. A single
step can cross tile boundaries. The Map Information history is shared among views and holds up to 100 steps.

`bank.rs` owns one document for each open tile. The `ToolFiles` service includes dirty tiles in the Map Editor's
Save All. The panel can also save one tile or every modified tile. Reloading a tile or all open tiles reads the requested
files before replacing any edits. A failed read, a changed revision or a concurrent save cancels replacement.
Reload clears the map information history because one step can affect more than one tile.

## Verification

The C# generator is `parity-app/Generators/MaptoolsWorldMap.cs`. The layout and tile modules compare positions,
pixel values and round trips with the reference data. `tests/world.rs` and `tests/world_map.rs` cover both sets
of fixtures, brush and fill results, undo, masks, underground images and failed reloads. The UI tests are
`geometry.test.ts`, `world-map.test.ts`, `e2e/map-world.spec.ts` and `e2e/map-world-map.spec.ts`.
Real game verification remains G93 in [what is to verify](../PROGRESS/to-verify.md).
