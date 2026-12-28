# Screen-space effects

`crates/sb-render/src/scene_pipeline/post/screen_space` implements the passes in
`Renderer/Scene/{SsaoPass,SsrPass,TaaPass,LightShaftPass}.cs`.
`ScenePipeline::new` orders them around [exposure and bloom](renderer-post-tonemap.md).

## Pass order

1. `ambient.rs` estimates occlusion from opaque depth and surface normals. It reduces the indirect contribution.
2. `reflection.rs` traces reflected rays against the visible scene. Where a ray hits, the traced light
   replaces the environment contribution. The surface inspector can display this result and the occlusion map.
3. `temporal.rs` resolves the jittered image against its own history. History resets after an inactive frame or
   a resize. Overlays and picking use a steady camera.
4. After exposure metering, `shaft.rs` thresholds the sky and spreads light toward the sun before bloom.
   The fade angle uses the forward axis indicated by the perspective projection. The editor camera looks along
   positive Z. Orthographic views skip shafts and reflections.

The viewport finishes one jitter cycle after a change, capped at 64 samples, then stops requesting temporal
redraws. A single offscreen picture has no history and uses a steady projection.

## Checks

`cargo test --locked -p sb-render --lib shafts_fade` turns the viewport camera toward and away from the sun.
`cargo test --locked -p sb-render --test scene_pipeline --test viewport_host` covers the reflected surface,
odd-sized occlusion targets, sky mask, temporal resize and return to idle.
See [screen-space effects](../packages/renderer-post-screenspace.md) for the frame dependencies.
