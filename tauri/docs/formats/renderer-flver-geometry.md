# The geometry of models (renderer-flver-geometry)

`crates/sb-render/src/flver_geometry` makes the vertices and indices that the graphics card gets out of a FLVER. From C# this is the
part of `FlverResource.cs` that isn't about materials, and `Utils/MeshLayouts.cs`.

## How it is used

1. `ModelFile::open` reads the tables of a file: materials, nodes, meshes and where their data is. Or the model was read already, as a
   `Flver2` or `Flver0`.
2. The materials say what their meshes need with a `MeshNeeds` each: the vertex format, which UV set goes where, whether the vertex
   color counts, and how far the shader moves vertices. Making those is renderer-flver-materials, from lines 1139 to 1191 and 1567 of
   `FlverResource.cs`. For Dark Souls 3 it first asks `fading_materials`.
3. `ModelFile::geometry`, `from_flver2` or `from_flver0` makes a `ModelGeometry`. Each of its meshes goes into the `GeometryPool` as it
   is. `nodes` are for the meshes with `has_node_in_normal`: their shader needs constant 50 (`NORMAL_W_BONE`) if the mesh `is_static`.

The shaders have to know the scale of the UVs, `uv_scale(version)` or `FLVER0_UV_SCALE` (constant 51 in C#).

`flver2::Tables` in `sb-assets` is new. `Flver2` is read with it too, so there is one reader of the tables.

## Two ways, as in the C#

The program reads files for the map directly, and the model and animation editors go by an object. The two couldn't become one: they
give different bytes, and a model that is being edited has no file. They share the vertex formats, the packing and all that comes after
the vertices. The differences that were kept:

| | From the file | From a model that was read |
|---|---|---|
| Normal | as it is stored | made to length 1 |
| Node in the normal | an index into the mesh's list of bones, which is resolved | taken as the node itself |
| Which meshes have it | also skinned ones, and normals of the type `Color` | only `UByte4` and `Byte4E` of those that aren't skinned |
| Second UV | a TEXCOORD with blend weights isn't one | it counts as one |
| 0xFFFF in a mesh with more than 65,535 vertices | starts a strip again, in face sets of 16 bits | is a vertex |

## Differences from the C#

- When a mesh is split across buffers, the C# forgets the normal at the start of each when it reads a file. A tangent in the second
  buffer then gives a wrong binormal. Here the normal is kept, and so is the third UV once it was found. That is what the C# does
  with a model that was read.
- An alpha that comes from a UV (`fade_uv`) stays when the vertex color comes after it in the file.
- Vertices of the sky format without a normal get zeros and not what was in the memory.
- A file that ends before its last vertex, a material that isn't there or parents of nodes that form a loop are errors or left out. The
  C# reads past the end or doesn't return.
- The size of the indices of version 0x20007 is read as `Flver2` does it. The fast reader of the C# expects fields that this version
  doesn't have.
- Edge-compressed indices use the reader in `sb-assets`, which also knows more than one group.
- The number of bad triangles is in the result. The C# writes it to its log, which whoever loads the model should do.

## How it was compared

`parity-app/Generators/RendererFlverGeometry.cs` makes random models: 8 for each of 9 games, 4 more of SpeedTree for Elden Ring and
Nightreign, and 16 of Demon's Souls, with 3 meshes each. They have all types of normals, tangents, colors and UVs that SoulsFormats can
write, face sets of all levels, strips, and indices of vertices that aren't there. It calls the C# methods that fill the vertices, both
ways, with materials that only have what the vertices depend on. `tests/flver_geometry.rs` compares every byte of the vertices and
indices, the face sets, bounds and transforms.

Not compared with the C#: meshes with more than 65,535 vertices, and edge-compressed ones, for which SoulsFormats has no writer. There
the two ways here are compared with each other. Models of the games themselves were not tried.
