# Port: nav-generate

## Crate

sb-navmesh (tauri/crates/sb-navmesh), module `nav_generate`. Generator parity/Generators/MaptoolsNavGenerate.cs, tests in
tests/nav_generate.rs. Package maptools-nav-generate. Written again from the C# on 2026-12-27, like [nav-rules](nav-rules.md).
Recast itself is [recast](recast.md).

## Ported

- `polygons`: Recast over the collision and blockers, and what follows it: faces of an even size, faces that follow the ground,
  reaching past ledges, the border with other maps, cutting out blockers, simplifying (NavigationGenerator.cs, NavTriangles,
  NavSimplify). It knows nothing of Havok, so NVM and NGP files can be made with it too
- `mesh`: a Havok navmesh of these faces
- `links`: jumps and falls (NavLinkGenerator)
- `file`: a file with a new navmesh, its face tree and cost graph, from another file of the map (NavGenFile)
- `regenerate`: the navmeshes of a whole map (NavigationRegenerate.cs)

The settings are `nav_model::NavGenParameters`.

## Not ported

- Collecting the collision of a map's parts: belongs to maptools-collision-world and maptools-nav-ui-generate
- `NvmGenerator` and `NgpRegenerate`: belong to the pages for those files

## Deliberate differences

- **`regenerate::apply` puts the entries of new meshes at the origin.** The new meshes are in the space of the map, but C# leaves
  the position, rotation and scale of an entry as they were, so where they aren't zero its new meshes end up in the wrong place.
  That matters for Dark Souls III, where 689 of 1,529 entries are turned. Nearly all of Elden Ring's are at the origin
- `regenerate::apply` changes the map it gets, or leaves it as it was if it fails. C# returns a new map that shares the NVA
- A face whose corners aren't in the file is an error. C# throws

## Tests

- `*.grounds.jsonl`: 320 made grounds with holes, steps, boxes, ramps and blockers, with settings changed at random. Compared are
  the counts of each step, the faces, the mesh with its links, and the bytes of the file
- `*.maps.jsonl`: 80 times all navmeshes of a map of `NavWorld` are generated from their own faces, some of which were raised,
  given to another model, or left out. Compared are the reports, the meshes, every file, the NVA and the NVC files. The meshes
  are first put where their entries place them, because of the difference above, which has a test of its own

Of 103 deliberate mistakes in the code, 88 made a test fail. These didn't:

- Ties and small tolerances: the 1e-4 around a line in `polygon` and `refine`, rounding half to even, and equal distances.
- Rules that no made ground needs: the longest edge when the settings have none, more than two rounds of taking out slivers in
  `mesh`, the fall height of links, a ground whose outlines are all empty, a cell count of 0, and a polygon of Recast that
  looks down.
- In `regenerate`: a pair of faces that is already linked, a gate that already has its face, and the face data index, which
  the step after it computes again.

## Not verified

- No collision of a real map was used, and no generated navmesh was tried in a game
