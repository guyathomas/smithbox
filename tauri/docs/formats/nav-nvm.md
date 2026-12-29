# Legacy navigation and individual face edits

Package `maptools-nav-nvm` lives in `sb-navmesh`.

- `nav_nvm::NvmMap` joins an ordered list of MSB parts with the binder, MCP rooms and MCG gate graph. A room can reference a missing file or share its NVM with another part. Pass the MSB placements from the current editor session to `NvmMap::build`, or use the byte and part readers in `nav_nvm::read`.
- The NVM, MCP and MCG edits work on copies. Preserve the original documents for undo. Moving vertices rebuilds the quadtree using the old root padding. Pass every affected placement to `with_room_boxes` and `with_nodes_following` to carry the room margins and gate positions. The graph weights scale with the ratio of new to old length.
- `update_binder` replaces edited members and handles additions and removals. The caller preserves the container compression and also supplies the loose files for DeS.
- `nav_faces` inserts and removes triangles in either NVM or Havok data. Havok triangles join oppositely wound open edges and splice in front of user edges. Deleting a face removes its links, opens adjacent edges, deletes unused corners and updates clearance blocks, trees and graph clusters. Feed `Change::face_map` and `edge_map` to the map's connector and node bank remapper. Legacy removals also return an updated MCG, or refuse to orphan a referenced gate.
- `nav_nvm::overlay` provides lines, triangles and picking for placed rooms and their graph. Both rendering and picking accept a working set of brush vertices. `validate` reports damaged topology, placements, entity references and graph inconsistencies.

## Verification

Run `cargo test --locked -p sb-navmesh --test nav_nvm --test nav_faces --test nav_nvm_scripts`. The original C# editors supply the fixtures via `dotnet run --project parity -c Release-linux -p:Only=MaptoolsNavNvm -- MaptoolsNavNvm` and the equivalent command for `MaptoolsNavFaces`.

The tests compare the entire generated DeS and DS1R NVM files byte for byte, including all 64 leaves. A pair of adjoining placed rooms and a third external room exercise gate painting, entity lists, graph updates, edits, overlays, selection, ray tests and deliberately damaged files. All eight generated Havok maps plus the three-cache ER mesh exercise user links during face edits. Tests check saved document hashes, clearance counts, graph updates, refusal reasons and every old index in the remap.

The `MaptoolsNavNvmScripts` generator adds DeS, DS1 and DS1R maps with six parts each, including shared and missing files and scaled and rotated parts. The tests compare file bytes, visibility, picking and diagnostics after each step. A request to remove an out-of-range room reports an error in Rust and leaves the files unchanged. In C# it leaves them unchanged without an error. The low-level graph operation can represent a loop, and the Map Editor still rejects requests to connect a node to itself.

Still to verify on retail data are DeS loose-file and binder consistency after a save, DS1R room margins after a brush stroke, AI traversal of a new gate, and a face removed at a cross-map connector followed by undo and reopen.
