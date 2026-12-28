# Port: nav-nvm

## Crate

sb-navmesh (tauri/crates/sb-navmesh), module `nav_nvm`. Generator parity/Generators/MaptoolsNavNvm.cs, tests in
tests/nav_nvm.rs. Package maptools-nav-nvm. Written again from the C# on 2026-12-27, like [nav-rules](nav-rules.md).

## Ported

- `NvmMap`, `NvmGameProfile`, `read`, `part_world`: the NVM files, MCP and MCG of a map of Demon's Souls or Dark Souls, and
  where its parts place them (NavigationNvm.cs)
- `geometry`, `edit`: moved vertices, entities, nodes and edges of the graph, and the room boxes and nodes that follow an edit
  (NavigationNvm.cs)
- `boxes`: the tree of boxes that the game looks triangles up with (NavigationNvmBoxes.cs)
- `models`: NVMs from polygons, the binder, names, rooms, gates and nodes (NavigationNvmModels.cs)
- `overlay`: what is drawn, and what is under the cursor (NavigationNvmOverlay.cs)
- `validator`: the 20 checks (NavigationNvmValidator.cs)
- `faces`: moving, adding and removing triangles (NavigationNvmVertexEdit.cs, NavigationFaceAdd.cs, NavigationFaceRemove.cs)

## Not ported

- Reading the MSB: the caller gives `read` the navmesh parts, so this crate doesn't need the map formats
- `WithFlags` and `WithEdgeCost`: a caller sets the field
- `NvmModelEdit.DefaultParameters`: belongs to generating

## Deliberate differences

- An edit changes the map or file it gets. C# returns copies. For undo a caller keeps a clone, which shares unchanged NVMs
- Rooms, files and entities are named by their position. C# holds on to the objects
- What leads out of a file is left out: triangles from drawings, gates and boxes, ends from edges. C# throws in some places
- A room whose part can't be placed (a size of 0 on one axis) is edited as if it stood at the origin

## Tests

- Three made maps, one for each game, with six parts: two share a file, one has none, and others are turned and scaled
- `*.jsonl`: 24 runs of 12 random steps, and 60 runs that make up to three values wrong before the checks and two more steps.
  After each step the bytes of all files are compared, and what the step returned

28 deliberate mistakes were tried. Those that no test finds: gates at exactly the same distance, and how far a node may be
from a gate (between 5 and 6 metres).

## Not verified

- No file of a real game has been read. What the C# comments say about the games' files was taken over
