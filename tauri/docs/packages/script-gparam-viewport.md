# GPARAM viewport

Use **Viewport Preview** to show the selected file's map or load another map from the project. Changes to a field can be previewed before saving. **Follow the selected value's time** uses the selected row's time for fields that vary through the day. Otherwise the viewport uses the time from Map Lighting. Enable the field highlighting option for tooltip notes on the groups and fields the renderer reads.

`ed_gparam::viewport` captures unsaved documents and their revisions under the project lock. `ed_map::scene::gparam` builds a backdrop on a worker and combines it with the lighting bank, BTL lights, irradiance volumes and lightmaps supported by the game. A pending load is checked against the current selection before publication. A temporary capture can set the time and render mode for its frame. Refresh events during a capture are applied when the editor regains the scene.

Bloodborne projects may have a loose GPARAM and a binder with the same name. When both are open, the selected
file supplies the light. Other open files can still supply shared fields and weather overlays.
The **Load assets** switch applies on the next map load. Switch to Game mode to inspect the lighting.

## Checks

- `SMITHBOX_REQUIRE_GPU=1 cargo test --locked -p ed-gparam --test viewport` uses a generated Sekiro map and two exposure values. It checks live values, undo, map changes, detached capture pixels and switching between same-named Bloodborne files.
- `cargo test --locked -p ed-map --lib scene::gparam::` checks map lookup and lighting choices.
- In `ui`, run `pnpm exec vitest run src/editors/gparam/viewport`. The headless `script-gparam-viewport.spec.ts` loads the selected map, follows a time edit, unloads the map and loads it through the picker.
