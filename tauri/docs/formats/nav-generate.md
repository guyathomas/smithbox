# Building navigation from collision

`sb-navmesh::nav_generate` accepts a flat list of collision triangles in mesh space. Each group of three points is one triangle. The caller gathers those points from the selected parts and applies their placements.

- `generate_polygons` rasterizes collision and the original solid blockers, then excludes the widened blocker volumes. Height projection uses the collision alone. The face shape chooses grid clipping or shared-edge refinement. The later contour pass samples the path to a proposed corner before splitting a slope. Boundary expansion checks the character's low and high paths against solid triangles. A final clipping pass and optional simplification finish the polygons.
- `generate` welds coincident points, closes T-junctions and makes the directed edge graph of a Havok mesh. `links::find` rejects short walks and obstructed routes before adding jumps or one-way falls.
- `build_file` takes the class set, flags and user data from a current template. It rebuilds the face trees and any supported cost graph, removes stale streaming and clearance data, and reloads the result through the game's Havok reader. A missing tree and cost graph makes the template unusable.
- `regenerate::prepare` grows reachable areas from explicit seeds and optionally the existing mesh. It assigns models and face data, transfers old links, moves landing faces and records all cuts. `regenerate::apply` works on its captured map and returns all replacements together. It remaps node banks by position, rebuilds gates and can stitch loaded neighbours. Generated vertices are in map space, so each replaced or new model gets an identity placement. This fixes the C# tool's double placement on translated, rotated and scaled models. Skipped models keep their original placement. A map split into quarters is rejected. The caller checks `Prepared::matches` against the live map and must also check the generation inputs and neighbour snapshots before installing a background result.
- `ngp::run` uses the same polygon pipeline with DS2-specific reachability, group assignment and flag voting. Mesh slots with no assigned faces keep their original data. A mesh above the format's 15-bit limit causes regeneration with a larger contour tolerance, up to three doublings followed by one attempt without contour splitting. The requested settings remain unchanged.

The single-tile heightfield is bounded at 64 million cells. The spatial queries keep oversized triangles separately and bound the total number of extra cell references. Nonfinite inputs, arithmetic that cannot advance a grid or sample, and unrepresentable mesh indices are rejected.

## Verification

Run `cargo test --locked -p sb-navmesh`. The linked C# generators are `MaptoolsNavGenerate`, `MaptoolsNavGenerateScripts`, `MaptoolsNavRegenerate`, and `MaptoolsNavNgpRegenerate`. Generate the DS2 source files with `MaptoolsNavNgp` first. Use `dotnet run --project parity -c Release-linux -p:Only=MaptoolsNavGenerate -- MaptoolsNavGenerate` with the generator name in both positions.

The synthetic fixtures compare ordered polygon and vertex float bits, generation counters, reloaded Havok bytes in eight worlds, whole-map reachability order, slots, cuts, bank remaps, and the resulting NVA, NVC and NGP files. The scripted tests add 320 terrains and 80 whole-map generations. They place the original meshes in map space before comparing all bytes with C#. A separate test checks world-space bounds on translated and rotated entries. The earlier regression suite restores C# placements after checking identity, then rebuilds the gates and projects `NodeBankPlacements` again for its byte comparisons.

Retail collision and in-game AI traversal still need a manual check.
