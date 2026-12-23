# Port: maptools-collision-geometry

What the agents that wrote it reported.

## Crate

sb-collision (tauri/crates/sb-collision). Generators CollisionShapes.cs, CollisionFallWalls.cs and
MaptoolsCollisionGeometry.cs in parity-app/Generators, tests in tests/shapes.rs, fall_walls.rs and collision_geometry.rs.
tests/shapes.rs also uses files of sb-hkgeom (tests/fixtures/mopp_build): when those change, run CollisionShapes again.

## Ported

- `CollisionEditorMesh` as `mesh`: decoding, ray casts, brushes, moving vertices, materials, and the input for a new shape
- `CollisionEditorShapes` as `shapes`: what a body's shape is, and new ones in its place, in hkp and hknp files
- `CollisionEditorFallShapes` and `CollisionEditorFallShapesAc6` as `fall_shapes`, and the search for the walls as
  `fall_walls`
- `CollisionBoxSubtractor` as `subtract`, `CollisionMeshSimplifier` as `simplify`, with .NET's `PriorityQueue`
- The weld of `TryBuildFlverGeometry`, which the simplifier needs, as `weld`. The Collision Editor and the Model Editor
  each have a copy of it
- `CollisionEditorNaming` as `naming`, `CollisionFlverReader` as `flver`, `CollisionEditorTool.FitPlane` as `plane`

## Not ported

- Dead code: `GetPlannedKinds`, `ShapeKind.Compound`
- `CollisionEditorFile` and `UpdatePreview`, which belong to the user interface and the viewport
- `CollisionEditorFallProtection`, which works on the open map

## C# bugs

All are kept, unless it says otherwise.

- **Where:** `CollisionEditorNaming.IsValid` **Problem:** digits of other scripts and a line break at the end pass, and
  `Suggest` then throws. The Rust gives an error
- **Where:** `CollisionEditorNaming.MaxLength` **Problem:** it is 7 for DES, DS1 and DS1R, whose IDs have 6 characters
- **Where:** `CollisionEditorNaming.Suggest` **Problem:** it means to stay below 900000 (9000 in older games), but goes on
  past that when the last number is in use
- **Where:** `CollisionBoxSubtractor` **Problem:** a triangle index past the end can hit a vertex that the cut has just
  added **Handled by:** an error. No decoded body has such an index
- **Where:** `CollisionBoxSubtractor.CutTriangle` **Problem:** a case marked "Shouldn't happen" did happen once in about
  140,000 random cuts. The triangle is then kept whole

## For the packages that build on this

- **maptools-collision-create, visual-model-collision:** run `simplify` as a background task that the user can cancel. An
  exactly flat mesh of 28,800 triangles takes it 4 to 12 seconds, and the time grows almost with the square of the triangles.
  `simplify` can't be stopped halfway yet, so it needs a check for that first
- **maptools-collision-ui:** Merge has to drop the triangles with a corner twice before it makes a shape. C# doesn't, and
  7,200 such triangles became 11,532 in a large mesh (havok-geometry-build-check.md). Merge finds the wall marks
  again by the triangles' places in the list, so those have to be counted after the dropping

## Differences

- The brushes don't reach a vertex with a NaN. C# takes it along and makes the rest of it NaN
- Meshes are vertices with triangles of three indices, where C# has a flat list of indices
- `subtract` fails if there are fewer materials or keys than triangles
- `naming` takes the game instead of the project type's name, and changes the case of ASCII letters only
- `flver` takes the project's reading options, which are static in C#
