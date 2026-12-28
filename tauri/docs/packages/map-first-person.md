# Walk a map

Load a map with collision loading enabled and choose First Person. Pick a spot on a visible collision or drop a spawn from the camera or selected parts. The tool checks the ground, slope and space for a player capsule. Editing coordinates tests exactly that position, so use the drop action to land on a floor. The tool lists missing models and reports collision rebuilds when a loaded map or its collision changes.

Enter First Person captures the pointer over the map. Use the displayed movement keys and mouse look. Running, jumping, flying, teleporting and releasing the mouse use the project's key bindings. The overlay can show the crosshair and the material underfoot. Named surfaces follow HitMtrlParam in the primary bank and work with the collision property encoded in the hundreds of the material ID. Without params the numeric ID still works.

Escape releases the pointer and pauses. Click the viewport to resume. The release key a second time or Exit First Person ends the session. A window losing focus or a viewport closing must always release the pointer. Choose whether to keep the final position or return to the old camera. Record Camera is a separate tool that stores clips for the view.

## Checks

- The Rust collision world tests cover extraction, edited files and cache invalidation. The movement fixtures compare capsule motion and controller steps against C#.
- Run `cargo test --locked -p ed-maptools --lib first_person` and `cargo test --locked -p ed-maptools --test first_person`. The second builds a walkable ER collision from the synthetic Havok template used by the wall tests. Set `UPDATE_FIXTURES=1` only to regenerate its pair of binder files.
- The canvas tests cover capture, refusal, blur, release and disposal. The browser workflow in `ui/e2e/map-walk.spec.ts` uses the same floor as the Rust test.

Check native mouse capture on Windows, macOS and Linux, including switching applications, closing a floating viewport and declining capture. Verify slopes, hit filters, material names and animated surfaces with retail projects.
