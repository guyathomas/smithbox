# Navigation rules and stitching

Package `maptools-nav-rules` in `sb-navmesh` contains two modules.

- `nav_rules` checks the NVA, NVCs, binder IDs, gates, node banks, and the cost graph used by BB, DS3 and Sekiro. The validator accepts an optional lookup of neighbouring maps. A missing NVA has a separate diagnostic because the Rust model requires an NVA.
- `nav_rules::vertex` keeps a working copy of a mesh in its own space, with picking and a weighted world-space brush. A commit creates a fresh Havok document, preserves bounds on unmoved axes, and rebuilds the face trees, cost graph positions and local clearance values. The brush also accepts the triangles of NVM and NGP files.
- `nav_rules::user_edges` creates one-way and bidirectional links, packs generated links by face, and repairs edge indices, vertices and the triangular pair blocks of each clearance cache. A refused manual edit leaves its input untouched.
- `nav_rules::NavBlocker` clips convex polygons against an oriented box. `nav_rules::volume` reads AC6 navigation volumes and outlines the top air band of their columns.
- `nav_stitch` places meshes and adjacent tiles, compares overlapping boundary edges and proposes new connectors, missing reverse links, broken connections and NVC files. Create the approved files before calling `apply`. Capture `nav_model::edit::ConnectionState` for undo and rebuild the affected gates separately.

To avoid pathological allocations in damaged files, clearance queries fall back to a linear scan for oversized segments. Stitching refuses an edge spanning over a million grid cells. The AC6 envelope bounds its temporary coverage grid to 32 million elements. An invalid mesh cluster index or vertex returns an error where appropriate.

## Verification

`parity/Generators/MaptoolsNavRules.cs` and `MaptoolsNavStitch.cs` call the original C# tool against the eight generated NavWorld maps. The fixtures include a generated ER mesh with three clearance caches. The Rust tests compare byte hashes of changed Havok files and NVAs, including deliberate damage, plus exact issue keys and locations, vertex coordinates, envelope lines, clip geometry and candidate fits. The stitch tests cover new NVCs in both map orders, missing counterparts and undo.

Run `cargo test --locked -p sb-navmesh --test nav_rules --test nav_stitch --test nav_issues_scripts --test nav_rules_scripts --test nav_stitch_scripts`. To regenerate a reference, run `dotnet run --project parity -c Release-linux -p:Only=MaptoolsNavRules -- MaptoolsNavRules`, substituting `MaptoolsNavStitch` for its cases.

The `MaptoolsNavRulesScripts` generator adds randomized checks to each world. These include 30 sets of deliberate damage per map, mesh edits with two clearance caches, links, added and removed faces, cost graphs, blockers, AC6 volumes and [stitching](nav-stitch.md). The tests compare issue counts and text, edited document bytes and ordered changes.

Real games still need a save/reopen and walkability check on large meshes. Check an ER cross-tile connection, a BB or DS3 rotated entry, a Sekiro cost graph, and an AC6 flight envelope. On maps with initial clearance caches, check brush latency and confirm that a link removed and undone returns its original clearances.
