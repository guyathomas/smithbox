# Port: nav-ngp

## Crate

sb-navmesh (tauri/crates/sb-navmesh), module `nav_ngp`. Generator parity/Generators/MaptoolsNavNgp.cs, tests in
tests/nav_ngp.rs. Package maptools-nav-ngp. Written again from the C# on 2026-12-27, like [nav-rules](nav-rules.md).

## Ported

- `NgpMap`, `NgpGameProfile`, `read`: the one NGP of a map of Dark Souls II (NavigationNgp.cs)
- `flags`: what the bits of a face mean, and what faces are colored by (NavigationNgp.cs)
- `geometry`: slopes, the faces in boxes, and moving vertices (NavigationNgp.cs, NavigationNgpVertexEdit.cs)
- `rebuild`: edges, the split tree, the gates between meshes and the links between gates (NavigationNgpRebuild.cs)
- `models`: meshes from polygons, names, and adding, replacing and removing meshes (NavigationNgpModels.cs)
- `strips`: ladders with their landings, and drops, cut into the floors (NavigationNgpStrips.cs)
- `overlay`: what is drawn, and what is under the cursor (NavigationNgpOverlay.cs)
- `validator`: the 23 checks (NavigationNgpValidator.cs)

## Not ported

- Reading the MSB: the caller gives `read` the navmesh parts and the map offset, so this crate doesn't need the map formats
- `WithFlags`: a caller sets the field
- `NgpModelEdit.DefaultParameters`: belongs to generating
- `NgpRegenerate`: belongs to maptools-nav-ui-ngp

## Deliberate differences

- An edit changes the `Ngp` it gets, and leaves it as it was if it fails. C# returns copies. For undo a caller keeps a clone
- A strip that can't be made is refused with the key of the text to show
- A drop says which mesh its upper end is in. C# leaves that out
- What leads out of a file is left out of drawings, and wrong in the checks. C# throws in some places
- An NGP with fewer flags than faces isn't written. C# writes a file that can't be read again

## Tests

- Two made maps, one for each version, with five meshes on several storeys: two meet at gates, one is the other way up, and
  one has two floors
- `*.jsonl`: 30 runs of 12 random steps, 40 of 4 ladders or drops, and 90 that make up to two values wrong before the checks
  and two more steps. After each step the bytes of the file are compared, and what the step returned

29 deliberate mistakes were tried. Those that no test finds: a cut that is less than 90 % filled, turning an edge onto one that
is there already, a shorter way around with more edges, gates that are between 5 and 6 cm apart, and how places are rounded
when edges without a gate are looked for.

## Not verified

- No file of a real game has been read, and no strip was tried in the game
- That a strip is refused when a mesh would get more than 32,767 vertices, faces or edges
