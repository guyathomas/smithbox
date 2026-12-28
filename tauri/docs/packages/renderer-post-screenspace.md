# Screen-space effects

The HDR passes follow Smithbox's order. Ambient occlusion reduces indirect light using the opaque depth and normal buffers. Reflections replace the environment contribution only where the ray hits another visible surface. Each smaller reflection texture samples the full-resolution image directly, following Veldrid's `BlitDownsample`. Temporal anti-aliasing resolves the jittered scene against a private history before exposure metering. Light shafts use that exposure to threshold the sky and spread light towards the sun before bloom.

All four passes honour the viewport preferences. Reflections and light shafts require perspective. Occlusion and reflection results are also available in the surface inspector. The normal camera drives overlays, picking and world-space labels. The history resets on resize and after inactive frames. When motion stops the viewport can finish one jitter cycle, with a cap of 64 samples on idle redraws. Single-frame offscreen captures have no history and use a steady projection.

The references are SsaoPass.cs, SsrPass.cs, TaaPass.cs and LightShaftPass.cs with the corresponding fragment shaders. Scene pipeline tests on Vulkan cover a traced reflected surface, half-resolution occlusion at odd viewport sizes, depth rejection, the sky mask, history resize and shader validation. A viewport host test checks that temporal sampling returns to idle.

## C# picture comparison

Set `SMITHBOX_REQUIRE_GPU=1` to make this check fail if no compatible graphics adapter is available.

`cargo test --locked -p sb-render --lib post_screenspace` replays 28 scenes from `parity-app/Generators/RendererPostScreenspace.cs` with two camera poses and matching depth textures per scene. The test checks the order of the passes on both frames and compares every HDR channel. Each absolute difference must be less than 1% of the greater of the input magnitude, reference magnitude and 0.05. Each effect must also make a visible change on at least four frames where it runs alone.

`LightShaftPass.cs` uses negative Z for the sun's fade angle and parallel blur even when the projection faces positive Z. The picture test replays that convention. Live viewports derive the forward axis from the projection, so turning toward the sun brings the shafts into view. The `shafts_fade_when_the_viewport_turns_away_from_the_sun` test covers both camera directions.
