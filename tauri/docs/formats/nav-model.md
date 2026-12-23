# Port: nav-model

Corrected after the check (see nav-model-check.md).

## Crate

sb-navmesh (tauri/crates/sb-navmesh), module `nav_model`. Generator parity/Generators/MaptoolsNavModel.cs, tests in
tests/nav_model.rs. Package maptools-nav-model.

It isn't a file format. It is what every part of the Navigation tool shares, for the games with Havok navmeshes: Bloodborne,
DS3, Sekiro, ER, AC6, Nightreign and Duskbloods.

## Ported

- `profile`: what differs between the games (`NavGameProfile`)
- `read` and `NavigationMap`: a map's NVA, navmesh binder and NVC files joined: which entry has which file, set, quarter and
  placement, and the connections with what they lead to
- `remap_navmesh`: connections after faces and edges were removed or moved
- `tree`: the face tree that the games look up faces with, built from a mesh
- `gates`: status, partners, costs by walking distance, rebuilding, adding, removing, moving
- `edit`: removing, duplicating, generating and adding models (navmesh entries with their files)
- `setups`: user edge setups
- `overlay`: the lines and triangles drawn over a map, and picking a face or gate with a ray
- `NavGenParameters` and `NavIssue`, which later packages share

## Not ported

- `NavigationOverlayRenderer` draws, so it goes with maptools-nav-ui-view
- `NavigationTree.Check` and `Decode`, and `NavGameProfile.PassabilityMask`: nothing calls them
- `NavSetups.Centres`: the translations of a setup's two transforms, which the user interface can read itself
- `NavHavok`: helpers for new faces and edges, which `sb_hkgeom::nav` makes unnecessary
- Whether a file has a clearance cache isn't kept with it. `sb_hkgeom::nav::clearance_caches` tells

## Deliberate differences

- Entries, gates and NVC files are named by their position in their list. C# holds on to the objects
- A `NavigationMap` can be copied, and the states for undo are copies of its lists. An NVC file belongs to one map; C# shares
  it between two maps that are open
- An edit works out the new files before it changes the map, and a failed one leaves the map as it was. C# can stop halfway
- A gate that is added to a navmesh without a place for one is refused. C# puts it at the origin
- Setting a cost between gates that have no place in the cost lists does nothing. C# throws
- Names of files in a binder are split at `\` and `/`. .NET does the same on Windows, but not on Linux, so the fixtures have
  only `/`

## Tests

`tests/fixtures/maps`: eight small maps in their game's folders, made with the C# generator, stitcher and gates (parity/NavWorld.cs).
Among them are a turned map, a tile whose files have another tile's name, meshes in quarters, files without a mediator, gates
that lead nowhere, and NVC files on both sides. The other navigation packages can use them.

`tests/fixtures/nav_model`: what C# reads from each map, and 125 random steps in five runs from the map as it was read. Then come up to 60 more in
three runs that begin with damaged lists: more than 16 gates, wrong indices, IDs and order, empty connectors, NaN. A step that C#
throws at is left out of those. After
each step the test compares its result or refusal, the bytes of the NVA and of all NVC files, and the bytes of each navmesh
file that changed. It also goes back to the state before each step, and forward again. rules.json has the rules of each game,
names, costs and parameters.

## Not verified

- No file of a real game has been read. The maps' navmeshes are generated ones of a few dozen faces.
