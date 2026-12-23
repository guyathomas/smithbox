# Check: havok-geometry-read

What the agent that checked it reported. Everything marked as fixed is in the crate, each with a test that fails without
it.

## Problems

Every shape, body, navmesh and edit that was tried gives C#'s numbers bit for bit. One edit wrote another file than C#.

- **Where:** src/nav.rs, add_user_edge_setups **Problem:** The map editor gives a new user edge array the same string as name and class name, and the tagfiles of 2016 and 2018 (SDT, ER, NR, DB) then store it once. Here it was stored twice, so the file differed and was 44 bytes longer. The test used two different names. **Fixed:** true
- **Where:** src/collision.rs and shapes.rs **Problem:** The limit on placed shapes didn't limit triangles. A file of 18 KB, with 19 lists that each hold the next one twice and a mesh of 1,000 triangles at the end, asked for 18 GB. Rust ends the whole program when an allocation fails; C# throws an exception, which most callers catch. Bodies, mesh storages, navmesh faces and cost graph nodes that use the same thing over and over had the same fault. A file may now give 16,777,216 triangles, 1,048,576 bodies and 1,048,576 placed shapes; more is an error. **Fixed:** true
- **Where:** tests/geometry_read.rs **Problem:** Of 35 deliberate faults, 10 passed the tests: padding in the transforms of placed shapes (C# clears it for some shapes and not for others; the generator always wrote 0 there), a mesh with packed or shared vertices only, more than 127 packed vertices, a marker primitive whose vertices exist, a convex piece of three points, bodies beside a mesh without triangles, a body with almost no rotation, and loose face trees and query mediators in the games that don't use them. The new fixtures catch all ten. **Fixed:** true
- **Where:** tests/geometry_read.rs **Problem:** Nothing tested BB, NR, DB_NT and Havok 5.1 (DES_51), which have registries of their own, or DB, which shares ER's. `classes_match` now compares, for all 14 profiles, which classes give triangles, and reads and writes each navigation class. No fault was found. **Fixed:** true
- **Where:** docs/formats/havok-geometry-read.md, "Ported" **Problem:** `hull::convex_hull` was said to be `ConvexHullBuilder.Build`. It is `CollisionGeometry.ConvexHull`. `ConvexHullBuilder` is other code (double precision, merged faces, points thinned to 96) and none of it is ported. **Fixed:** corrected there

## Found and left

- `ConvexHullBuilder` (Build, IsClosed, TryBox, FitBox, Spread and the rest) is needed by the Collision Editor, the Model Editor's collision tool, the port, and the shape builders. It belongs to havok-geometry-build.
- `CreateEmpty` and `ShallowWithVertices` of `IHavokNavMeshEdit` have no function of their own. Navmesh generation, regeneration and moving vertices use them. `graph.create("hkaiNavMesh")` with `NavMesh::default()`, and a copy of a `NavMesh` with other vertices, do the same.
- A compressed mesh that fails gives no triangles here. C# makes them one by one, and three callers catch the exception and keep those made before it: FirstPersonCollisionReader, PortPhysics and PortPhysicsHkp. This only matters for damaged files.
- `FaceTree::write` is an error for a tree without `treePtr`. In C# `SetNodes` is too, but setting its domain does nothing.
- hkpConvexVerticesShape with a damaged, huge `numVertices`: C# usually runs out of memory and the shape fails. Here the points that exist are used.
- A convex piece whose first shared vertex index and descriptor add up to exactly 2,147,483,647: C#'s index overflows and the whole mesh fails. Here only that piece isn't taken for one.
- Two user edge arrays added in two calls with the same class name store it twice. C# stores it once if both calls pass the same string object. The map editor only adds one if there is none.
- The convex hull takes time by the square of its points, as in C#: 20,000 points on a sphere take 3 seconds.

## C# bugs

- Reading a packfile with a damaged array count goes on for that many elements. One of 1,600 bytes (DES) was still being read after 10 minutes; it is an error here at once
- A tagfile whose type is its own parent overflows the stack in `HavokTypeBuilder.InheritListsFrom`, which ends the program
- `FirstPersonCollisionReader.TrianglesOf` says that it gives the same as `CollisionGeometry.Submeshes`, but keeps some triangles of a body that fails. `Submeshes` leaves the body out

## Checked and right

- Every member of `CollisionGeometry`, `HavokViewMath` and the views in Physics.cs and NavMeshEdit.cs was read beside its Rust counterpart, for each SDK's Physics.cs and Primitives.cs. Apart from `CreateEmpty` and `ShallowWithVertices`, all are ported, or are plain list operations that `Vec` has. `CompressedTriangles`' `keyed` only saves time.
- The dead code named in havok-geometry-read.md has no callers, apart from `getMeshBVH`, whose only caller (`hknpCollisionMeshBuilder`) has none itself. `GetPrimitiveVertex`, `GetShapeKey` and the vertex functions of the 2014 and 2019 `hknpCompressedMeshShapeData` are dead too.
- C# has no triangles for some shapes, such as hknpScaledConvexShape, hknpMaskedShape, height fields, hkpSimpleMeshShape, and hknpSphereShape before 2019. `append_triangles` gives false for exactly the same ones.
- What the editors read by reflection (motion type and id, mass, shape properties, material tables) can be reached through `BodyRef::record` and the shape's record.

## Remaining risks

- No real game file was tested.
- The limits are guesses, far above any known file. Reaching them takes about 0.6 GB.
- Tested on Linux x64 only. There, circles match bit for bit too; on Windows the C runtime differs.
- About 5% of the damaged tagfiles that sb-havok reads are refused by C#, mostly for padding that isn't zero or a bad count in the list of objects. That reader wasn't checked.

## Tests

In tauri: cargo fmt --all --check and cargo clippy -p sb-hkgeom --all-targets --locked -- -D warnings are clean. cargo test -p sb-hkgeom --locked passes 11 tests and a doc test. sb-havok's tests pass. The new fixtures are 40 KB; regenerating left all the others byte-identical, except the four navigation files with the added user edge array.

Comparison with C#, by scratch programs that aren't in the repository. Rust's overflow checks were on, except for the last 98,772 damaged files:

| What | Tried | Different |
|---|---|---|
| Whether a new object of each class in 14 registries gives triangles | 14,814 | 0 |
| Transforms, boxes, cylinders, vertices and keys, with NaN, infinities and -0 | 200,000 | 0 |
| Convex hulls, up to 255 points | 30,000 | 0 |
| Random collision files of the 14 profiles | 3,859 | 1, the overflow above |
| Random navigation files of the 9 profiles that have them | 2,520 | 0 |
| Files written after 108,000 random edits of those | 7,516 | 0 since the first fix |
| Damaged files that both sides can read | 128,745 | 35 |

The random files have nested and scaled instances, null shapes and variants, empty and odd lists, face and edge data of several values each, several meshes to a file, and numbers out of range. Of the 35 damaged files, C# ran out of memory for 10. The other 25 have damage in the tagfile's list of objects, after which the two readers list the objects in another order or take another one as the root. One more file has a shape that holds itself, which C# can't survive.

Without comparison: 190,470 damaged files with overflow checks and 163,380 without, and 99,830 graphs damaged in memory (null, wrong and missing objects, wrong types, cycles, NaN, extreme numbers, lists cut and extended), with every public function called on them. Nothing panicked, and nothing took longer than 0.2 seconds.
