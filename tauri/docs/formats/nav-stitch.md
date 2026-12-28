# Port: nav-stitch

## Crate

sb-navmesh (tauri/crates/sb-navmesh), module `nav_stitch`. The generators are `MaptoolsNavStitch` and `MaptoolsNavRulesScripts`. Tests live in
`tests/nav_stitch.rs` and `tests/nav_stitch_scripts.rs`. Package maptools-nav-rules, together with [nav-rules](nav-rules.md).

## Ported

- `find`, `EdgeFit` and `gap`: the open edges of navmeshes that lie along each other (NavigationStitch.cs)
- `plan`: which connections of a map no longer fit, which are missing, and the change to the NVA and NVC files
  (NavigationStitchPlan.cs). `NavConnectionState` is `nav_model::edit::ConnectionState`

## How to use it

Pass the mesh set, neighbouring map lookup and `PlanOptions` to `plan`, then show its proposals. Make each of `new_nvcs` with `new_nvc` and add it at the end of
`NavigationMap::nvcs`. Take a `ConnectionState` for undo, then `apply`. Rebuilding the gates afterwards (`gates::rebuild_pairs`)
is up to the caller, as in C#.

## Deliberate differences

- A stored connection is named by where it is: file, connector and position. C# holds on to the object. So a plan is only for the
  map as it was planned for. A connection that is no longer at its place is left alone
- A tile's name whose numbers can't be read has no neighbours and no offset. C# throws

## Tests

27 plans for each of the eight maps, with meshes moved, connections taken away and changed, and loose and tight parameters.
Tiles of the open world get copies of the map beside them, with and without an NVC file. The plan, its order, what was applied and the
bytes of the NVA and all NVC files are compared.

## Not verified

- No file of a real game has been read
