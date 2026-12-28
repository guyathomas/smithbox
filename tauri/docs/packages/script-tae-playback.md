# Time Act playback

`ed_tae::playback` pairs the selected Time Act with an animation and simulates event windows at the requested time. It resolves attack and behavior rows, hand and weapon choices, masks, turn angles, hit markers, throw ranges and animation layers. `ed_tae::viewport` owns the corresponding actors and applies these results to each pose. Other editors can share the event and anchor helpers without changing the user's Time Act selection.

The graph, transport and viewport use one clock. A temporary capture can hold the clock and seek, then restore playback if the user has not superseded it. Document and character versions are checked before installing a loaded scene.

The Model Editor's character, object and part loading preferences also apply to Time Act. A disabled base mesh keeps its rig and animation available for posing, event placement and timing.

## Checks

- `cargo test --locked -p ed-tae --lib playback::` includes simulation samples generated with the C# playback code.
- `SMITHBOX_REQUIRE_GPU=1 cargo test --locked -p ed-tae --test viewport` exercises the actor, timeline and capture lifecycle with generated data.
- In `ui`, run `pnpm exec vitest run src/editors/tae` and the headless `script-tae-playback.spec.ts` and `script-tae-ui-timeline.spec.ts` cases.
