# Port: recast

What the session that wrote it reported.

## Crate

sb-recast (tauri/crates/sb-recast), generator parity/Generators/MaptoolsRecast.cs. Package maptools-recast.

It isn't a file format but a library: DotRecast.Recast 2026.3.1, which `NavigationGenerator` makes the polygons of a new
navmesh with. The reference is the assembly of that version from NuGet, decompiled, since its source isn't in this
repository.

## Ported

Everything that `RcBuilder.Build(..., config, solid, false)` runs for `NavigationGenerator`, and what the generator calls
before it:

- `RcConfig` from the settings the generator has, and the size of the grid
- marking walkable triangles by slope, and rasterizing triangles into a heightfield
- the three filters of spans: low hanging obstacles, ledges, low height
- the compact heightfield, erosion by the agent's radius, areas of convex volumes
- the distance field and watershed regions, with merging and dropping small ones
- contours, with their holes joined to them
- the polygon mesh: triangulation, merging into convex polygons, removing border vertices, neighbours, portal edges

Each step is public, so that tests can compare them one by one. `build` runs all of them.

## Not ported

- **Item:** Tiles, monotone and layer regions, heightfield layers, the detail mesh, Detour, other build settings **Reason:** The generator doesn't use them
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

## Where the C# fails

The C# throws on some inputs, and the caller then shows an error. The Rust returns an error in the same step:

- a stray vertex very far away, or one that isn't a number, so that the grid has no or too many cells
- a span at the very top of the 1,048,575 levels
- more than 62 walkable layers in a column beside a span
- a region with several outlines, or with a hole but no outline
- a triangle that rounding gives more corners in a cell than fit the C#'s buffer

A grid that is too large for the memory is an error too, rather than the end of the program.

## Tests

`tests/fixtures`, 1.5 MB, from the C# library:

- shapes.jsonl: single shapes such as ramps, stairs, bridges, holes, stacked floors, volumes, and the settings for large characters
- random.jsonl: random maps of boxes, ramps and soups of triangles
- odd.jsonl: the same with damaged settings and points: not a number, infinite, far away, negative, zero
- sort.jsonl: .NET's order of equal items

For every case the tests compare each step's values by count and hash, and by value where there are at most 800. The
generator itself fails if its steps give another mesh than `RcBuilder.Build`.

Beyond the fixtures, a scratch program compared 3,200 more random cases in the same way, with Rust's overflow checks on.
All were the same. The lines no fixture reaches are errors that need a broken heightfield, or no memory left.

Speed, on a hilly map of 256 by 256 metres with 1,500 boxes (149,072 triangles, 1280 by 1280 cells), release builds on
the same machine: 1.7 s and 120 MB here, 3.4 to 4.6 s and 330 to 430 MB in C#. Both make the same 6,766 polygons.

## Not verified

- Windows: CI runs the fixtures there, but they were written on Linux. The one function that can differ between systems is
  the cosine of the greatest slope, where a triangle with exactly that slope could become walkable or not.
- Collision of a real map. This needs maptools-nav-generate and game files.
