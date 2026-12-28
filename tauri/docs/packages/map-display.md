# Display Groups

Use Display Groups in the Map Editor to preview which objects a player can see. The preview belongs to one map view. Switching to another view leaves its filters alone. Show All clears a collision preview. The current preview mask and changes to a part's saved groups are separate operations.

## Preview and edit

- Click or drag down the Shown column to change the preview. The count buttons select parts that use a group or collisions that show it. The list can omit unused rows.
- Select a collision or an object standing on it, then use View From Collision. Loaded destinations of connect collisions have their own masks. Where the game uses them, nearby navmeshes can add more groups for map pieces and objects. Select Linked Collisions locates the extra sources.
- The Selection page identifies inherited groups and explains visibility. Nearby assignment weighs the closest eligible objects in the same map. Use the count and agreement threshold to control the vote.
- The Edit page changes the stored groups. A mixed tick means some of the targets have that group. A column stroke makes one undo step even if the selection shares a collision. The four loader previews and alternate arrays appear for supported games. Other layouts offer backread, standing draw, navmesh or connect groups when available.
- Presets use `.smithbox/MSB/Display Groups.json` in the project. Names, unsigned words, order and LastUsed are compatible with the C# editor. A stale list cannot overwrite an external change.

## Automatic assignment

Choose a map or all loaded maps. Rebuild assigns groups from the walkable floors of loaded collisions, including a visibility test against the collision world. Fill keeps existing groups where possible. The controls set how many positions to sample, eye height, distance, neighbour inclusion, asset collision and alternate group handling. Check the result for missing floors, borrowed groups and connections into a rebuilt map.

A single undo step restores the previous arrays. Changing a map, selection, group preview or collision source during a run invalidates the pending result. An unchanged mask leaves the original split between the condition field and the stored group words intact.

## Checks

- `parity-app/Generators/MaptoolsDisplayGroups.cs` and `MaptoolsDisplayFields.cs` generate the C# expectations. The Rust tests compare 24 automatic assignments, 63 proximity votes and 24 loader cases.
- `cargo test --locked -p ed-maptools --lib display` and `cargo test --locked -p ed-maptools --test display` exercise the algorithms and the editor commands. The command tests use an isolated project, a synthetic collision and map history.
- `ui/e2e/map-display.spec.ts` covers preview, named masks, collision selection, property changes, undo and automatic assignment through the headless viewport. The editor tests also exercise the sign bit of each 32-bit word.
- The synthetic project has a single flat floor. Check multi-map visibility and game-specific loader behavior on retail maps as listed in G110.
