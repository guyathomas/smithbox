# Meshes in a scene (renderer-mesh-proxies)

`crates/sb-render/src/mesh_proxies` puts models, collision, navmeshes, and triangles or lines that are made at run time into a scene, with
their materials. From C# this is `Renderable Proxies/{RenderableProxy,MeshRenderableProxy}` and the `Providers` of models and raw meshes.

## How it is used

1. `MeshScene::new` gets the `SceneResources`, the `ViewLayout`, a set of the scene and the `ChangeSender` of the scene. There is one for
   each set that meshes go into. `set_options` tells it the settings `Viewport_Enable_Selection_Outline` and `Viewport_Wireframe_Enable`.
2. A `MeshProxy` is one object. It gets its sources: a `Handle` of a resource that `HasMeshes`, which doesn't have to be loaded yet, or
   parts that are there. A character that is made of several models is one proxy with several sources.
3. `change` changes its `MeshLook`, which all of it shares: place, visibility, what a click selects, whether it is selected, opacity, tint,
   lightmaps, instances. `change_source` changes the `SourceLook` of one model: where it is in the object, which of its meshes are shown, and
   what moves them (`MeshPose`). Both can be called from any thread. Dropping the proxy takes it out.
4. `with_listener` tells when meshes have come or gone, so that a marker can stand in for a model that has none.

What draws the scene has to run its `ChangeQueue` in each frame, call `GeometryPool::flush_after`, without which the last meshes of a load
stay away, and call `RenderScene::request_wireframes` in the wireframe view.

A package that brings another kind of mesh (renderer-collision-navmesh) implements `HasMeshes` for its resource and makes a `MeshPart` for
each mesh. `MeshPart` says everything about how it is drawn, and `pipelines.rs` makes the pipelines of that and the look. Objects of
the same model share its parts.

A change of something that is in the scene is made before the next frame. What is new waits its turn, as when a map is loaded. A mesh
isn't there until its geometry is on the card and all of its pipelines are made. If it needs other pipelines later, because it is selected for
example, it is drawn as before until those are made.

## Wireframes on cards that can't tell where an edge is

The C# has a geometry shader for this, which wgpu doesn't have. Most cards tell the shader where in its triangle a pixel is. For others
`copies.rs` makes a copy of each mesh whose triangles share no vertices, when the wireframe view is first shown. It reads the mesh back from
the card on a thread of its own. Until its copy is there a mesh looks as always. A mesh that is skinned at the moment stays so on such cards,
because its weights go by the numbers of its vertices.

## Differences from the C#

- An outline of a mesh that isn't deformed goes the right way. The C# reads the UVs of the model in place of its normals there.
- An outline follows the filter and the draw groups of its mesh. In the C# it is shown whatever they say.
- Several instances of a mesh that is moved as a whole by an animation are all moved. The C# leaves that out.
- The first pipelines of a mesh are always made on other threads. The C# makes them at once if nothing is loading, and the picture stands still.
- A mesh without triangles, or whose material has only dummy textures, isn't there at all. In the C# it is a draw of nothing. It still
  counts for the bounds.
- `ModelFilter::only` is the number of the mesh in the model, not among those that the masks leave.
- There is no cache of providers. The parts are kept in the resource, and the pools share that.
- An object with instances and an empty list of them draws nothing. The C# draws the mesh once.

Not here: the kind of marker that stands in for a missing model, in [renderer-debug-primitives](renderer-debug-primitives.md); `MaterialOracleCapture`, for
renderer-preview-capture; and the providers of collision and navmeshes, for renderer-collision-navmesh.

## How it was compared

`parity-app/Generators/RendererMeshProxies.cs` has the C# put 260 made-up meshes of all kinds into a scene, and writes down the descriptions of
the pipelines, the draws, the bytes of the instances, the bounds and the visibility. `src/mesh_proxies/parity_tests.rs` does the same and
compares all of that, but for the differences above. `tests/mesh_proxies.rs` has pictures and clicks, changes, instances, the wireframe view and
several threads, and `tests/flver_model.rs` a model that is loaded, loaded again and unloaded.

Not tried: real models, and the wireframe view on a card that knows the edges, as the one that the tests have doesn't.
