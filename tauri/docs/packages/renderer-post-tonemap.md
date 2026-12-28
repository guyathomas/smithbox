# HDR post-processing and presentation

The viewport's Game mode runs the light meter, bloom, glow, optional surface inspection, tone map and FXAA in that order. The overlay is drawn after presentation. Editor mode retains the original square root of the linear scene and allows normal inspection.

The GPU measures weighted mean log luminance with a single 256-thread workgroup. The 64 by 64 grid uses the same repeating linear sampler as `AutoExposurePass.cs`, so the outer samples in a small viewport can include pixels from the opposite edge.

The GPU stores the adaptation state across frames and publishes a four-float readback without waiting for the card. `ViewportHandle::exposure` exposes that reading to the rendering controls. While the adaptation speed is positive, live views redraw until the exposure is within 0.005 EV of the target. `ExposureReading::settled` reports when the reading is within the C# capture tolerance of 0.02 EV. A separate capture pipeline meters its own camera and goes directly to target exposure without changing the live state.

The two light filters each have downsample and upsample chains with one through eight levels. The final sum is deferred to the tone map unless a later pass needs the composited image. The display supports clamp, extended Reinhard, ACES fit, Yebis filmic and Bloodborne exposure, plus per-channel and hue correction and interpolation between two 16-point RGB cubes from a project atlas.

The pass references are `AutoExposurePass.cs`, `BloomPass.cs`, `ToneMapPass.cs`, `ColorGradingLuts.cs`, `FxaaPass.cs`, `SurfaceViewPass.cs` and the corresponding GLSL files under the original shaders. The screen-space package supplies the ambient occlusion and reflection textures for the two dependent debug views, and selects temporal antialiasing.

## Checks

Set `SMITHBOX_REQUIRE_GPU=1` to make these checks fail if no compatible graphics adapter is available.

- `cargo test --locked -p sb-render --lib post_tonemap` replays 48 two-frame scenes from `parity-app/Generators/RendererPostTonemap.cs` using the recorded intervals. Each of the four exposure values must differ from the C# measurement by less than 0.0002. The test also checks viewport readback, redraw requests, pass order and every displayed RGBA byte, with a maximum difference of two levels. The LUT test checks the atlas checksum, the order and ownership of its entries, lookup fallbacks and a malformed TPF.
- `cargo test --locked -p sb-render --lib scene_pipeline` validates WGSL, lighting records, LUT packing, lookup and override precedence.
- `cargo test --locked -p sb-render --test scene_pipeline --test viewport_host` exercises GPU presentation, frame order and capture. The flat-field readbacks cover exposure state, all curves, changing bloom chains, both light additions, resizing, tone correction and display values that bypass the curve.
