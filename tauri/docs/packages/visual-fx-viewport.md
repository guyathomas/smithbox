# Effect preview

The FX Editor synchronizes the active effect and its dependencies with a viewport in `ed_fx::viewport`. Playback can pause, seek backwards by replaying the simulation, and restart. The editor can follow the moving emitter, frame a selected branch and display shapes, axes and counters. Framing uses the complete extent even when the corresponding debug shapes are hidden.

`ed_fx::display` also supplies the map and animation editors with effect geometry, textures, lights and timeline cues. Its shared library is tied to a graphics card and the revisions of the source documents. Every stage owns the live instances and their time. A replaced card or changed dependency requires new resources.

## Checks

- `SMITHBOX_REQUIRE_GPU=1 cargo test --locked -p ed-fx --test viewport` exercises a generated FXR, rewinds the simulation and checks the scene is released.
- `cargo test --locked -p ed-fx --lib` covers branch selection and playback changes.
- In `ui`, run `pnpm exec vitest run src/editors/fx/viewport` for the toolbar and preview events. The headless `visual-fx-viewport.spec.ts` seeks, rewinds and replays two effects, switches the emitter to swing motion and changes the displayed shapes.
