# Port: havok-geometry-read

What the agent that wrote it reported, corrected after the check (havok-geometry-read-check.md).

## Crate

sb-hkgeom (tauri/crates/sb-hkgeom): modules `shapes`, `collision`, `hull` and `nav`. Generator
parity/Generators/HavokGeometryRead.cs, tests in tests/geometry_read.rs. `sb-havok` gained `Record::unserialized` and
`Record::set_unserialized`.

## Ported

- `CollisionGeometry`: bodies with their transform and name, the triangles of a file by shape, the triangles of one
  body, and the triangles of a compressed mesh with their shape keys. For every SDK: hkp shapes of DES, DS1, DS2, DS2S
  and DS1R, hknp shapes of BB, DS3, SDT, ER, NR, DB and AC6. Files of BB, NR and DB aren't among the fixtures, but their
  classes are compared
- The physics views of each SDK (`Physics.cs`, `Primitives.cs`) as one enum, `shapes::Shape`. It goes by class, since a
  registry only has the classes C# has views for
- `CollisionGeometry.ConvexHull` as `hull::convex_hull`, because reading a convex shape needs it
- The compressed mesh codecs that are used: packed and shared vertices, shape keys
- `IHavokNavMesh`, `IHavokNavMeshEdit`, `NavMeshEdit` and the views behind them: faces, edges, vertices, clearance
  caches, face trees, query mediators, user edge setups, cost graphs, and the named variants of the root

## Not ported

- `ConvexHullBuilder`, another hull, which the shape builders and the editors use. It goes with havok-geometry-build
- `CreateEmpty` and `ShallowWithVertices` of `IHavokNavMeshEdit`: `graph.create("hkaiNavMesh")`, and a copy of a `NavMesh`

Dead code, which nothing calls, or only other dead code:

- hk2014 `hknpCompressedMeshShapeData.getMeshBVH`, `getSectionBVH`, `TryGetShapeKeyTriangle`, `GetPrimitiveVertex` and
  `GetShapeKey`
- `hkcdStaticTreeCodec3Axis4/5/6.Decompress*`
- `HavokShapeGenerator_hk2014.cs`, `NavVolumeBuilder.cs`, hk2014 `Builders/*`

## C# bugs

- **Where:** `CollisionGeometry`, shapes that contain themselves **Problem:** the stack overflows and the program ends
  **Handled by:** an error past 64 levels, or past 1,048,576 placed shapes or 16,777,216 triangles in a file
- **Where:** a compressed mesh whose sections point outside its lists **Problem:** the whole shape fails with an
  `ArgumentOutOfRangeException` **Handled by:** kept, as an error for that shape. The fixtures have both kinds
- **Where:** a tagfile made from nothing with an `hkaiAnnotatedStreamingSet` **Problem:** C# has no hash for the type, so
  it can't write it **Handled by:** the same error from sb-havok. Files that have one can be read and written

## Deliberate differences

- `NavMesh`, `ClearanceCache`, `FaceTree` and `DirectedGraph` are copies: read one, edit it, and write it back. C# edits
  the Havok object itself
- An edge carries its unserialized padding byte (`PaddingByte`). C# keeps such bytes in a table by object, so they move
  with the edge there too
- `HavokDocument.Objects` of a C# tagfile also lists the structs inside arrays; `ObjectGraph` has only objects that can be
  pointed at. None of the classes looked for here is ever such a struct
- C# only lets the cost graphs of 2014 and 2016 be edited. `DirectedGraph::write` works for every SDK

## Exactness

The arithmetic is `sb_io::numerics`, so positions are the same bit for bit. Only spheres, capsules and cylinders of the hkp
games take their circle from the C runtime's sine and cosine, and are compared to 0.0001.

## Tests

- 25 collision files with bodies, submeshes, failing shapes and compressed triangles with keys
- 60 hulls, with flat, collinear and repeated points
- 4 navigation files: read, written unchanged, written after 21 kinds of edit, and after dropping variants
- Three more collision files with cases that the random ones leave out, and the shape classes of all 14 profiles
- Damaged files: 60 per file in the test. 116,000 were tried once without a panic or an endless loop

No file of a real game has been tried.
