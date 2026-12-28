# Time Act playback

`ed_tae::playback` pairs the selected Time Act with an animation and simulates event windows at the requested time. It resolves attack and behavior rows, hand and weapon choices, masks, turn angles, hit markers, throw ranges and animation layers. `ed_tae::viewport` owns the corresponding actors and applies these results to each pose. Other editors can share the event and anchor helpers without changing the user's Time Act selection.

The graph, transport and viewport use one clock. A temporary capture can hold the clock and seek, then restore playback if the user has not superseded it. Document and character versions are checked before installing a loaded scene.

The Model Editor's character, object and part loading preferences also apply to Time Act. A disabled base mesh keeps its rig and animation available for posing, event placement and timing.

In the viewport, open **Settings → Settings → Display Nodes** to change the size of dummy polygons and nodes or scale their labels from 0.25 to 5. These preferences are shared with the Model Editor. Time Act applies the marker sizes inside the current pose, preserving the camera position and any animation blend. Label size and the base colors of bone and dummy labels update immediately.

## Checks

- `cargo test --locked -p ed-tae --lib playback::` includes simulation samples generated with the C# playback code.
- `SMITHBOX_REQUIRE_GPU=1 cargo test --locked -p ed-tae --test viewport` exercises the actor, timeline and capture lifecycle with generated data.
- `cargo test --locked -p ed-preview --lib changing_marker_sizes` compares scaled spheres and arrows with newly built markers and checks their label positions.
- In `ui`, run `pnpm exec vitest run src/editors/tae` and the headless `script-tae-playback.spec.ts` and `script-tae-ui-timeline.spec.ts` cases.
