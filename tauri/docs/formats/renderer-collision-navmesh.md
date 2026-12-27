# Collision and navmeshes (renderer-collision-navmesh)

What the 3D view draws of `.hkx`, `.nvm` and `.nvva` files. The C# is `Renderer/Resource Types/{HavokCollision,HavokNavmesh,NVMNavmesh}Resource.cs`,
`Renderer/Providers/{Collision*,HavokNavmesh*,Navmesh*}.cs` and `Map Editor/Utils/HavokCollisionMeshBuilder.cs`.

## Where it is

- `crates/sb-render/src/collision`: `CollisionLoader` makes `CollisionResource`, `HavokNavmeshResource` and `NavmeshResource` of files. The
  shaders are those of `basic_shaders`.
- `crates/sb-hkgeom/src/nav_volume.rs`: `NavVolume`, the volumes that AC6 can be flown through, and which sides of their cells to draw.
- `Handle::replace` of the pools puts an edited resource in place of a loaded one.

## For map-scene and the collision editors

- `CollisionLoader::add_to(loaders)` adds all three kinds. `set_settings` is for what is loaded afterwards, as in the C#.
- A collision part gets the colour of its hit filter by `MeshLook::collision_color`, which `hit_filter_color(settings, game, filter)` gives.
  Set it again when the colours change.
- An edit is shown by `CollisionLoader::show_edited` or `show_edited_navmesh`, with the edited document. Everything that draws the resource
  then changes, also if the number of bodies is another one.
- `MeshOptions::see_through_collision` is set by the host of a viewport.
- The triangles aren't kept, as nothing in the C# but its unused ray casts reads them. A click goes by the picture.

## Different from the C#

- For Sekiro the C# takes the document of the map editor's bank, because only that was read with the types of the binder. Here the pool
  reads those for every game, so an edit that isn't saved has to be shown again after its map was loaded anew.
- **A broken `.nvm` file only leaves itself out.** In the C#, a triangle that points past the vertices also keeps everything from being
  drawn that shares the memory with it.
- The bounds of a navmesh with a cost graph are around both. In the C# they are only around the graph, so that the mesh can disappear while
  it is still on the screen.
- A navmesh next to a volume in one file is drawn too. The C# only draws the volume.

## Checked

- `src/collision/parity_tests.rs`: 17 collision files of 8 games, 4 navmeshes with cost graphs, 6 volumes and 3 `.nvm` files give the same
  vertices and indices as the C#, byte for byte. So do the colours of hit filters and whether collision is see-through, in 24 settings.
- `tests/collision.rs`: files are loaded, drawn, clicked, seen through, edited and unloaded.

## Not checked

- Files of the games, above all of BB and NR, and Sekiro collision with the types of its binder.

Fixtures: `parity-app/Generators/RendererCollision.cs`.
