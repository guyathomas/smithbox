# Behavior viewer

The Behavior Editor resolves a character's animation sources and connects the selected generator to a playable clip. The catalog can play another clip on the same character, and the controls can hold a pose, seek or return to the selection. Missing and ambiguous sources are reported in the viewer. The viewer plays resolved animations and their layers. It does not execute the game's full behavior system.

`ed_havok::viewport` stages clip data separately from displaying it. It validates the active graph, request order and actor before publishing a prepared clip. A temporary capture owns its seek only while the actor and request are still current.

## Checks

- `SMITHBOX_REQUIRE_GPU=1 cargo test --locked -p ed-havok --test viewport` uses a generated character and clip catalog. It follows a selected generator, checks held and manually chosen poses, supersedes a capture and unloads the actor.
- In `ui`, run `pnpm exec vitest run src/editors/behavior/viewport`. The headless `havok-behavior-viewer.spec.ts` exercises the generator and catalog together.
