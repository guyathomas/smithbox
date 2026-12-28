# map-scene: the 3D view of the Map Editor

`ed-map/src/scene` and `ui/src/editors/map/scene`. C#: `MapViewportView`, `MapViewportHandler`, `MapResourceHandler`, `BasicFilters`, `FrameAction`, and
the drawing part of `Entity` and `MsbEntity`.

## Where

- `mod.rs`: `MapScenes`, a part of the project, with all open viewports. A view can have several. An event only tells a viewport that something changed: the
  project is read when its next picture is due.
- `groups.rs`: the draw groups of an object, its own or those of the collision it stands on. `drawn.rs`: what an object is drawn as, without a graphics card.
- `picture.rs`: what a viewport has to know of the project. Only maps that changed are read again.
- `resources.rs`: which files a map needs, and the loads that all viewports of a project share. `shown.rs`: the meshes and markers.
- `owner.rs`: `Owner` is the `ViewportOwner`: it keeps the scene as the maps are, moves what is dragged, and has the placement orb.
- `commands.rs`: `map/viewport/*`.
- On the page: `Viewports.svelte` with one or more viewports in a grid, and `filters.ts` with what each game can hide.

## For other packages

- `groups_of(map, object)` has the groups by their role and whose they are. `read_drawn` has the description of everything in a map.
- `Shared.scenes` on the page has the viewport of each view that was used last. `shared.frame(api, view, objects?)` moves its camera, and
  `shared.placement(api, view)` is where new objects go, or null without a viewport. `shared.select` also frames.
- `Shared.menus` has the menu of an object and that of an empty place, for whatever shows objects outside the contents.
- An object needs new meshes only when its `Shape` changes. Everything else changes the ones it has.
- Grass, walls, edges, fog and region filters are in [map-scene-dressing](map-scene-dressing.md).
- What lights it in Game mode is in [map-lighting](map-lighting.md).
- Still to come: moving with keys (maptools-transform), what
  the overlays show (maptools-visibility-overlays) and other groups (maptools-display-groups). The filters for some of these are there already.

Never lock the project while `Open::shown` is locked.

## Different on purpose

- Several viewports of a view are beside each other in one panel, not in tabs.
- While objects are dragged only their proxies move. The edit, one undo step, is made at the end.
- A map piece without a file has a marker, so it can be found. C# draws nothing.
- Framing by a double click in the contents uses the same distance and offset as F.
- Selecting an object from another panel, such as a reference or a problem, always frames it.
- Letters in the contents are shortcuts: F frames. They no longer go to the row that begins so.
- The contents are under the list of maps, and the tools under the properties.
- The Navmeshes filter comes with the Navigation tool, whose drawing it shows.

## Tests

`cargo test -p ed-map --lib scene` draws a small map of Sekiro with a real device: map pieces, objects, collision, markers, dragging, framing, clicking and two
viewports. Groups and shadow flags are compared with the C# for the maps of ten games, with random values (`parity-app/Generators/MapScene.cs`).
`pnpm vitest run src/editors/map`, and `e2e/map-scene.spec.ts`: a map with markers, framed and clicked, and four viewports. No map of a real game was opened.

Deliberate mistakes that no test finds: the place of a prefab of The Duskbloods, models that are unloaded with a closed map, and files that are loaded twice.

## To check with real files

- A map of each game looks as in the C# program: models, textures, collision, regions, lights.
- A large map of Elden Ring loads in about the time of the C# program, and moving around and dragging stay smooth.
- Edited collision is drawn at once, and undo puts the old one back.
