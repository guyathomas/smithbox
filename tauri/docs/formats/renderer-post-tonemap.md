# Exposure, tone mapping and colour grading

The reference passes are `Renderer/Scene/{AutoExposurePass,BloomPass,ToneMapPass,ColorGradingLuts,FxaaPass,SurfaceViewPass}.cs`.
The renderer uses the lighting and post-effect settings of the current map.

## From the HDR scene to the display

- In `crates/sb-render/src/scene_pipeline/post`, `exposure.rs` meters the scene after temporal resolution.
  The live viewport adapts over successive frames. `probe.rs` publishes the measurement as an
  `ExposureReading` for `ViewportHandle::exposure`. A snapshot has an independent meter.
- [Light shafts](renderer-post-screenspace.md) run after the measurement. `bloom.rs` filters the scene's
  bright pixels and the separate glow target. When possible, the tone map adds the two results directly.
- `surface.rs` provides inspection views. A view that already represents display colours bypasses the tone curve.
- `scene_pipeline/tone_map.rs` and `ToneMap.wgsl` apply the selected curve and colour correction.
  `post/grading.rs` loads the project's texture packages through `ColorGradingLuts::load`.
  `resolve` selects the two `GradingSlots` for the requested area and lookup IDs.
- `fxaa.rs` can smooth the final image when temporal antialiasing is inactive. The overlay follows presentation.

## Checks

`cargo test --locked -p sb-render --lib scene_pipeline` validates shader layouts and lookup precedence.
`cargo test --locked -p sb-render --test scene_pipeline --test viewport_host` exercises adaptation,
bloom and glow, tone curves, surface views and captures. See [HDR presentation](../packages/renderer-post-tonemap.md)
for the supported curves and texture formats.
