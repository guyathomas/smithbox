# Port: recast

What the session that wrote it reported, corrected after the check (see recast-check.md).

## Crate

sb-recast (tauri/crates/sb-recast), generator parity/Generators/MaptoolsRecast.cs. Package maptools-recast.

It isn't a file format but a library: DotRecast.Recast 2026.3.1, which `NavigationGenerator` makes the polygons of a new
navmesh with. The reference is the assembly of that version from NuGet, decompiled, since its source isn't in this
repository.

## Ported

Everything that `RcBuilder.Build(..., config, solid, false)` runs for `NavigationGenerator`, and what the generator calls
before it:

- `RcConfig` from the settings the generator has, the bounds of the vertices, and the size of the grid
- marking walkable triangles by slope, and rasterizing triangles into a heightfield
- the three filters of spans: low hanging obstacles, ledges, low height
- the compact heightfield, erosion by the agent's radius, areas of convex volumes
- the distance field and watershed regions, with merging and dropping small ones
- contours, with their holes joined to them
- the polygon mesh: triangulation, merging into convex polygons, removing border vertices, neighbours, portal edges

`build` runs the steps from the filters on. Each step is public too, so that tests can compare them one by one.

## Not ported

- **Item:** Tiles, monotone and layer regions, heightfield layers, the detail mesh, Detour, other build settings **Reason:** The generator doesn't use them
- **Item:** The switches that turn the three filters off **Reason:** The generator always has them on
- **Item:** `RcPolyMesh.flags`, `maxpolys`, contours' raw vertices **Reason:** Nothing reads them
- **Item:** Timers, progress, and warnings on the console **Reason:** Nobody sees them. The generator only looks at the mesh

The border is here though the generator always sets it to 0: with 32,768 regions or more, region numbers have the
border's bit, and the same code runs.

## What the result depends on

The generator's later steps use the order of vertices and polygons, so the mesh must be the same number for number, not
only the same shape. For that:

- all arithmetic is `f32` in the order of the C#, and integers wrap where the C#'s can
- holes and diagonals are sorted with .NET's own unstable sort, since equal lengths are common on a grid. The sort is a
  copy of the private one in `sb-containers`; both could use one in `sb-io`
- rounding to even, as `MathF.Round`, for the region sizes
- `bounds` has the C#'s rule for coordinates that aren't numbers: what came before is forgotten. The generator then makes
  the box higher for blockers with `MathF.Min` and `Max`, which have another rule

The normals of the polygons point up, which `NavigationGenerator` calls counter-clockwise from above.

## Where the C# fails

The C# throws on some inputs, and the caller then shows an error. The Rust returns an error in the same step:

- a map with 65,534 or more corners of contours in total, or more than 65,535 polygons. This is the one that a large real
  map with many separate areas can reach
- a stray vertex very far away, or one that isn't a number, so that the grid has no or too many cells
- a span at the very top of the 1,048,575 levels
- more than 63 walkable layers in a column beside a span
- a region with several outlines, or with a hole but no outline
- a triangle that rounding gives more corners in a cell than fit the C#'s buffer
- a hole around a removed border vertex with fewer than 3 corners, or more than fit

Too little memory is an error too where the arrays grow with the grid or the regions. That holds where the system refuses
memory it doesn't have, as Windows does. Linux may end the program instead. Empty parts of a grid take next to no memory,
as in C#.

## Deliberate differences

- Polygons of at most 1 or 2 corners are an error. The C# takes these settings and makes polygons without an area.
- The new numbers of merged regions come from a table instead of a search through all regions for each, with the same
  result. A map with 35,000 regions takes the C# several seconds there.

## C# bugs

All are kept, since the mesh depends on them:

- **Where:** RcContours, removing segments without a length **Problem:** After a corner is removed, the one that moves up in its place isn't looked at, so two of the same can stay
- **Where:** RcMeshs, triangulation of overlapping outlines **Problem:** The length that decides which corner is cut is that to the corner after the diagonal's end
- **Where:** RcMeshs, the shortest diagonal **Problem:** With numbers so large that the length wraps to below zero, the next one replaces it whatever its length
- **Where:** RcMeshs, neighbours **Problem:** 65,535 marks the end of a list of edges and is also the number of an edge. In a mesh with more edges than that some polygons lack neighbours
- **Where:** RcRegions and RcContours, the walk around a region **Problem:** It stops after 40,000 steps, so a longer outline is cut short

## Tests

`tests/fixtures/recast`, 1.8 MB, from the C# library:

- shapes.jsonl: single shapes such as ramps, stairs, bridges, holes, stacked floors, volumes, and the settings for large
  characters; also what is at the edge of a rule, such as 63 and 64 layers, 35,000 regions and an outline that is too long
- random.jsonl: random maps of boxes, ramps and soups of triangles
- odd.jsonl: the same with damaged settings and points: not a number, infinite, far away, negative, zero
- maps.jsonl: larger maps with what real ones have: storeys joined by ramps, many small areas, volumes, long corridors, rooms
  that meet at a corner, 64 layers
- meshes.jsonl: contours made by hand or at random, for the last step alone
- sort.jsonl: .NET's order of equal items

For every case the tests compare each step's values by count and hash. Up to 400 values are kept as well, so that a
difference can be shown. The generator itself fails if its steps give another mesh than `RcBuilder.Build`.

Speed, on a hilly map of 256 by 256 metres with 1,500 boxes (149,072 triangles, 1280 by 1280 cells), release builds on
the same busy machine: 1.8 to 3.3 s and 115 to 150 MB here, 4.2 to 5.5 s and 370 to 430 MB in C#. Both make the same 6,766 polygons.

## Not verified

- Windows. The fixtures were written on Linux. The one function that can differ between systems is the cosine of the
  greatest slope, where a triangle with exactly that slope could become walkable or not.
- Collision of a real map. This needs maptools-nav-generate and game files.
