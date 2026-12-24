# Markers, lines and simple surfaces (renderer-debug-primitives)

`crates/sb-render/src/debug_primitives` draws what the editors put into the 3D view besides models: the boxes of regions, the cones of lights,
the arrows of bones and dummy polygons, handles, paths, and overlays of many lines or triangles. Each has one colour. From C# this is
`Debug Primitives/*` without the gizmos, `DebugPrimitiveRenderableProxy`, `RenderableHelper` and `DbgMaterial`.

## How it is used

1. A `Shape` is a list of points, two for a line or three for a triangle. There is a function for each kind, and `Shape::lines` and
   `Shape::triangles` for overlays.
2. `Primitive::new` puts one on the graphics card. Make it once and let all markers that look alike share it. It is freed when the last of them
   is gone.
3. A `PrimitiveProxy` shows a primitive in a `MeshScene`, the same that meshes go into. `change` changes its `PrimitiveLook` from any thread.
   Dropping it takes it out.
4. `Marker` lists everything in a map or a model that has a marker, and `Marker::look` gives its shape, its colours from the settings, and the
   set of the scene it belongs in. `Markers::add` makes the proxy. Dummy polygons and bones go into the overlay.

What draws the scene has to do the same as for [meshes](renderer-mesh-proxies.md): run the changes and flush the geometry.

`PrimitiveLook::order` stands for three switches of the C#:

| C# | Here |
|---|---|
| none | `Opaque`: it hides what is behind it, also where its colour is faint |
| `RenderTranslucent` | `Transparent` |
| `RenderTranslucent` and `RenderBeforeTranslucents` | `BeforeTransparent` |
| `RenderOverlay` | `OnTop`: drawn last. What is in front of it still hides it, as in the C#. |

`RenderOccludedOnly` is `only_hidden`. When the size of dummies or bones is changed in the settings, new ones have it, and those that are
there keep theirs until they are made again, as in the C#.

## Differences from the C#

- `bounds` are those of the shape. In the C# most shapes say -1 to 1 whatever they are, so that a box that is 2 high or a tree that is 12 high
  vanishes at the edge of the view while it can still be seen, and small ones count as large. What a camera looks at (`framing`) is
  as in the C#, because a dummy polygon of 5 cm shouldn't fill the view.
- Overlays needn't be cut into pieces of 16,000 lines or 10,000 triangles. A large shape has 32-bit indices.
- Vertices only have a place. The C# also gives them a colour and a normal, which no shader reads.
- A grid can never be clicked. In the C# whoever makes it has to turn that off.
- `RenderOverlay` can be turned off again. In the C# any change turns it on.
- A shape without lines draws nothing. The C# fails.

Left out, because nothing in the C# program uses it: `SkeletonBoneRenderableProxy`, the variance of colours, the marker with a forward and an up
arrow in two colours, spheroids and boxes with crosses, the bush, and `DbgPrim{Skybox,SolidArrow,SolidBone,SolidSpotLight,WireArrow,WireBone,
WireCapsule,WireChain,WireRay,WireSpotLight,Bulb}`, as well as the `RayCast` of shapes.

Not here: the gizmos and what makes the grid, for renderer-gizmos-grids, and the fog that is drawn in the box of a fog volume. Its box is
`MarkerShape::CenteredBoxFill`.

## How it was compared

`parity-app/Generators/RendererDebugPrimitives.cs` writes down four things from the C#, and `src/debug_primitives/parity_tests.rs` compares them:

- the lines and triangles of all shapes that are used, whatever their order, to within 0.00001;
- the shape, the colours and the switches of 47 markers, with the settings of the program and with two sets of made-up ones;
- 160 markers of all kinds that are put into a scene: the pipelines, the draws, the bytes of the instance and the material, the bounds, and what
  is seen;
- the sizes of 60 lights.

`tests/debug_primitives.rs` has pictures and clicks in both sets of a scene, changes, what hides what, and a grid.

Not tried: a real graphics card, where lines may be thicker or thinner than in the C#.
