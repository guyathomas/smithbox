# Port: havok-geometry-build

What the agents that wrote it reported.

## Crate

sb-hkgeom (tauri/crates/sb-hkgeom): the module `builders` and most of `hull`. Generators HavokCompressedMeshBuild.cs,
HavokMoppBuild.cs and HavokConvexBuild.cs in parity/Generators, tests in tests/compressed_mesh_build.rs, mopp_build.rs and
convex_build.rs. The folder isn't called `build`, because the root .gitignore leaves out folders of that name.

## Ported

- `HavokCompressedMeshBuilder` as `compressed_mesh`: sections, the trees over them and over the triangles, shape keys,
  FromSoftware's parameters
- `CollisionShapeBuilder.ToShape` (2016, 2018, 2019) and `HavokCompressedMeshGenerator_hk2014.ToShape` as one function,
  `mesh_shape::add_compressed_mesh`, which goes by the SDK of the file
- `HavokShapeGenerator` without `GenerateFlverCollision` as `primitives`, `HavokCollisionMaterials` as `materials`
- `MoppCompiler` and `MoppCode` as `mopp`, `HkpMeshShapeRebuild` as `hkp`
- `ConvexHullBuilder` as `hull::Hull`, `PolytopeConnectivity` as `polytope`, `MassPropertiesBuilder` as `mass`
- `ConvexShapeBuilder`, `ConvexShapeBuilder2014` and `ConvexShapeBuilder2019` as one function each for hulls, boxes and
  the mass of an existing shape, in `convex`

New is `hkp::copy_object`, which copies an object with all it refers to into another file of the same game. C# can use an
object of another file as it is. `OrientedBox::to_hull` and `Hull::triangles` are for the preview of new shapes.

## Not ported

Dead code, which nothing calls:

- `BuildCompressedMeshShape`, `BuildExternMeshShape` and `ReplaceMeshShape` of every SDK, `HavokShapeGenerator_hk2014.cs`,
  `HavokShapeGenerator_Shared.cs`, `HavokShapeGenerator.GenerateFlverCollision`
- `CollisionMaterialPicker.GetShapeMaterials`, `ConvexShapeBuilder.TryBuildBox`, `MoppCode.Explain`
- The branches of `MoppCompiler` that write the opcodes 09, 51 and 52, which can't be reached
- Parameters that no caller passes: `inertiaFactor`, the hull for `SetMassProperties`, the flags of a 2014 polytope

## C# bugs

All are kept, unless it says otherwise.

- **Where:** `HavokCompressedMeshBuilder.Build` **Problem:** a triangle whose second and third corner are the same vertex
  is stored the way the games store a convex piece. In a mesh with more than 1024 shared vertices it is read back as one:
  3,200 triangles went in and 3,319 came out. The editor drops such triangles before
- **Where:** the same, past 32,767 sections (about two million triangles) **Problem:** numbers wrap and the mesh is broken.
  Not tested
- **Where:** `MoppCompiler.Compile` without triangles **Problem:** the code is meant to let nothing through, but a query
  over all of x passes and runs into bytes that are no instruction. C# then throws, and the Rust gives an error
- **Where:** `MoppCode.Walk` with code that jumps back **Problem:** it never ends **Handled by:** an error after a number of
  instructions that goes by the length of the code
- **Where:** `HkpMeshShapeRebuild.SetMaterial`, for DS2S **Problem:** only 16 bits of the material are stored, so 70001
  becomes 4465. And material 0 is read back as the one before
- **Where:** `HkpMeshShapeRebuild`, objects that are cloned **Problem:** bytes of members that Havok doesn't serialize get
  lost, such as the material stride of DES
- **Where:** `ConvexHullBuilder.Principal` with a volume or mass past the range of a float **Problem:** an
  `ArithmeticException` **Handled by:** an error. Even larger hulls get no mass properties, without a message
- **Where:** `ConvexHullBuilder.Build` with many points almost in a plane or almost at the same place **Problem:** the hull
  can stay open. It did for 696 of 108,110 random ones
- **Where:** `ConvexHullBuilder.MinHalfAngle` for regular prisms of 5, 6, 10 or 15 sides **Problem:** the angle is right
  between two steps, so the C runtime's arc cosine decides. The result can differ between Windows and Linux
- **Where:** `MassPropertiesBuilder.PackVector3` **Problem:** a wrong scale for vectors shorter than about 1e-29. The
  smallest of them took C# 17 seconds. The Rust gives the same result at once
