# DS2 navigation meshes

Package `maptools-nav-ngp` in `sb-navmesh::nav_ngp` joins the NGP and the MSB navmesh parts by index. The MSB map offset places every mesh. Loading and drawing never move the stored coordinates.

- A flag edit changes only the selected words. A vertex edit keeps the existing half-edge numbering. Replacing a mesh keeps its runtime slot. Rebuilding computes new face trees and edge rings only for the requested meshes.
- Gate discovery compares both orientations and matches the closest boundary edges first. Connected runs on side A determine gate order. Gates on untouched mesh pairs keep their positions. The rebuild rewrites the packed IDs and both incidence tables after sorting.
- Ladder landings and one-way drops use a local triangulation. A cut splits and flips edges, floods the enclosed faces, checks the projected area and restores the previous geometry if any side fails. A ladder can bridge an open boundary or have a detached end. The result records which floors joined and which meshes changed. A failed drop returns an error before changing the file.
- The validator reports incorrect flags, winding and half-edge ownership, missing or unused gate edges, graph order, invalid IDs and missing faces in the split tree. The overlay accepts in-progress vertices for the brush. Its gate picking and face picking use placed coordinates.

## Verification

Run `cargo test --locked -p sb-navmesh --test nav_ngp --test nav_strips --test nav_ngp_scripts`. The original fixtures come from `dotnet run --project parity -c Release-linux -p:Only=MaptoolsNavNgp -- MaptoolsNavNgp` and the equivalent command for `MaptoolsNavStrips`.

The linked generators build the two NGP versions, a five-mesh map with interrupted seams, and upper and lower platforms in shared and separate meshes. Comparisons cover the complete NGP bytes and later save hashes, including modified vertices, model changes, damaged references, overlays and strip placement.

The `MaptoolsNavNgpScripts` generator adds scripted edits to two five-mesh maps. The `.script.ngp` suffix keeps their files separate from the original DS2 and DS2S fixtures on case-insensitive filesystems. After each operation the tests compare the full file hash, the diagnostic order and the operation result. The displayed slope allows two units in the last place for differences in the platform's inverse cosine.

The game permits more than two faces on a shared edge. Extra faces use side 1 and the original two owners retain their neighbour rings. Duplicate triangles are rejected. A malformed face on a different mesh cannot prevent a floor search, and an invalid mesh cannot be repacked. The editor also refuses to rebuild more than 128 meshes in one NGP. The C# scripts demonstrate that writing such a file overflows the seven-bit mesh IDs.

On a retail DS2 and Scholar map, check the displayed offset, group assignment for a newly added mesh, ladder use in both directions and a one-way drop. Reopen the saved map and verify untouched geometry, the event-controlled flags and the selected gate links.
