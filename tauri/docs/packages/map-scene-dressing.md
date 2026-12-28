# map-scene-dressing: grass, walls, ledges, fog and region filters in the 3D view of the Map Editor

`ed-map/src/dressing` and `ed-map/src/scene/dress.rs`. C#: the display halves of `GrassBank` (with `GrassPlacement`), `WallBank`, `EdgeBank` and
`FogVolumeBank`, `RegionFilters`, and the `Apply…` methods of `MsbEntity`.

## Where

- `dressing/` has what is shown, without a graphics card or a scene:
  - `grass.rs`: which rows of `GrassTypeParam` a part has, and where the plants stand (`scatter`). The same seed gives the same plants as in the C#.
  - `walls.rs`: `WallGeometry`, the triangles of a low collision by their shape keys, and the cells of a WALL file on them.
  - `edges.rs`: the points and lines of an EDGE file, and the edges of an object's own binder.
  - `gparams.rs`: which GPARAMs belong to a map and a weather, and the value of a field at a time of day. `fog.rs`: the fog of a box from those.
  - `regions.rs`: `map/regions/types` and `map/regions/show`.
- `scene/dress.rs` puts it into a viewport. `Wanted` is read with the project, `DressFiles` works out on other threads what is missing, and an object shows
  it (`Worn`) when it is made.

## For other packages

- maptools-edge-walls: `WallGeometry::ray_cast` finds the triangle under the pointer, and `edge_markers(edge, selected)` marks an entry of a file.
- map-lighting: `AreaFiles`, `StoredGparams`, `weather_overlays` and `value_at`. `StoredGparams` has the files as they are saved, not as they are edited.
- Whatever changes a WALL, an EDGE, a collision or a param needs to do nothing: the viewports see it with the next picture.

## Different on purpose

- What an object shows stays until the new one is made, so nothing flickers while a setting is dragged.
- Edges and walls follow changes of their settings, and grass those of the params, at once. In C# the map has to be loaded again.
- Grass comes by itself when the params are loaded after the map.
- The outline of a box of fog can always be seen, also where the fog is thin.
- The types of regions can be hidden in all games. C# lists them for six, from a list of its own. Here the types are those that the maps have.
- The type `SFX` of Sekiro has its own name. C# calls it "Wind SFX".

## Tests

`cargo test -p ed-map --lib dressing` compares plants, cells of walls, rays, ledges and fog with the C# for made-up files
(`parity-app/Generators/MapSceneDressing.cs`). `--lib scene` draws them with a real device on a small map of Sekiro and one of Nightreign, with edits, hidden
objects, and params that come later. The menu is in `viewports.test.ts` and `e2e/map-scene.spec.ts`. No map of a real game was opened.

## To check with real files

- Grass of Elden Ring and Sekiro stands where the C# program has it, and a tile full of it stays smooth.
- Walls and ledges of a Sekiro map lie on its collision.
- A box of fog in Elden Ring looks as in the C# program, by day and night and in bad weather.
