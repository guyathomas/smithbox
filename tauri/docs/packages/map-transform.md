# Transform and duplicate

Use **Transform** in the Map Editor to move, turn, scramble or snap a selection. The increment controls offer five editable steps each for position and rotation. Discrete mode moves once per key press. The shortcut toggles that mode even with the tool closed. The fixed-angle setting uses radians, while rotation increments use degrees.

When rotating a group, choose whether each object turns in place or all turn about their shared centre. Pull to Camera accounts for map offsets and uses the configured gizmo origin. Scramble uses independent axis ranges. Resetting one property leaves the others alone.

**Snap to Floor** supports six directions. Its depth view excludes the selected objects and their children. Choose visible meshes, map collision or both. A positive offset continues in the direction of travel. Group mode moves everything by the same displacement. Individual mode uses one depth view for a limited number of objects and reports any limit. The arrows are a preview. Applying samples the depth again and checks that the view, selection, maps and settings have stayed current.

**Duplicate** includes ordinary copies, copies in another map and replication patterns. **Property Actions** can clear groups, IDs and collision masks. An enemy that inherits its collision's display groups shares the owner's edit. Assign Collision Below updates the two collision reference slots on supported assets. It tries high collision first and leaves the walking tool's cached world intact.

## Checks

Run `cargo test --locked -p ed-maptools --lib --test transform --test collision_world`. The motion expectations use `parity-app/Generators/MaptoolsTransform.cs`. The collision suite exercises a real depth request and reads the result back from the Map Editor. Use `SMITHBOX_REQUIRE_GPU=1` to require the graphics test.

`ui/e2e/map-transform.spec.ts` covers placement steps, keyboard input, reset, duplication and undo. On a full project, compare rotated map offsets, differently sized assets, a selection spread across multiple levels and a long snap distance with the original editor.
