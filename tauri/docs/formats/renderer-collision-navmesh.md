# Collision and navigation meshes

`crates/sb-render/src/collision` builds surfaces from Havok collision files, navigation meshes, AC6 navigation volumes
and NVM files. The C# references are `Renderer/Resource Types/{HavokCollision,HavokNavmesh,NVMNavmesh}Resource.cs`
and `Map Editor/Utils/HavokCollisionMeshBuilder.cs`.

## Loading and editing

Use `with_collision` to register the three resource readers with a pool. The loader uses the binder's type
compendium when one is available. For a live edit, `CollisionResource::from_document` and
`HavokNavmeshResource::from_document` accept the in-memory Havok document. A pool handle can publish a replacement
with `Handle::replace`. The scene keeps its previous parts alive until it takes the new ones.

`Surface::nvm` checks triangle indices and preserves gate colours. A Havok navigation resource can contain a
mesh and a volume together. Its cost graph is a separate line part. `volume_mesh` removes faces covered by adjacent
cells while retaining the grid planes used to draw a slice.

## Colours and visibility

`collision_color` distinguishes connected, high and fall protection collision. The per-instance `hit_filter`
lookup checks the game's overrides before computing a default colour. The walkable filter keeps the base colour
for ID 100 in DS2 and DS2S and ID 8 in other games. Rebuild the pipeline if a settings change switches
`transparent` between opaque and translucent rendering.

Run `cargo test --locked -p sb-render --test collision` for file-order normals, gate flags, per-game colour
and opacity rules, and adjacent volume cells. See [collision geometry](../packages/renderer-collision-navmesh.md)
for the coordinate spaces used by the viewport.
