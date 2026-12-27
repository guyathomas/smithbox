# Port: nav-rules

## Crate

sb-navmesh (tauri/crates/sb-navmesh), module `nav_rules`. Generator parity/Generators/MaptoolsNavRules.cs, tests in
tests/nav_rules.rs. Package maptools-nav-rules, together with [nav-stitch](nav-stitch.md).

It was written again from the C# on 2026-12-27, because the first version was lost before it was merged.

## Ported

- `validator`: the 29 checks of a map's NVA, navmesh files, connectors and NVC files (NavigationValidator.cs)
- `user_edges`: adding and removing links between faces of a navmesh, with its clearance caches (NavigationUserEdges.cs)
- `cost_graph`: the coarse graph of Bloodborne, Dark Souls III and Sekiro for long paths: making, checking and moving it
  (NavigationCostGraph.cs)
- `clearance`: how large a character can pass where, worked out again around moved vertices (NavigationClearance.cs)
- `vertex_edit`: moving vertices, with the ray and the finished file (NavigationVertexEdit.cs). `moving` has what the NVM and
  NGP modes share with it: which vertices move, and how far
- `face_add` and `face_remove`: adding a triangle and removing a face, with links, caches, face trees and the cost graph
  (NavigationFaceAdd.cs and NavigationFaceRemove.cs; their NVM halves are in [nav-nvm](nav-nvm.md))
- `blocker`: a box whose inside is cut out of polygons (NavigationBlocker.cs)
- `volume_envelope`: the lines around the space of a fly volume (NavigationVolumeEnvelope.cs)

## Not ported

- `NavMeshState`: an edit works on a copy of the mesh and its caches, so there is nothing to put back
- `NavUserEdges.Check` and `MismatchedBlocks`, and `NavBlocker.Contains`: nothing calls them
- `NavIssue.Key` and `Describe`: `mark_inherited` compares the parts itself

## Deliberate differences

- Navmesh entries are named by their position. C# holds on to the objects
- A mesh whose faces or edges lead out of it is an error. C# throws, sometimes halfway through an edit
- `user_edges::add_all` returns the two edges of each link. C# returns all of them in the order of the mesh
- Negative faces of a link can't be written down. C# refuses them

## Tests

- `*.issues.jsonl`: every map as it is, and 30 times with up to six values made wrong. Each kind of issue occurs, and the texts
  of all issues are compared through a hash
- `*.hkx`: the smallest navmesh of each map with two clearance caches, which the made maps don't have. The values are those
  that the C# code works out if every vertex counts as moved
- `*.meshes.jsonl`: links, cost graphs, clearances, vertex edits, and added and removed faces on that mesh. After each step the bytes of the whole file
  are compared. Some runs begin with a damaged cache
- `shapes.json`: boxes, fly volumes and pairs of edges

15 deliberate mistakes were tried here and in `nav_stitch`. All that change a result are found.

## Not verified

- No file of a real game has been read
- The speed of `clearance` on meshes as large as the games'
