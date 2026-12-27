# The end of a picture (renderer-post-tonemap)

From the light of the scene to the colours on the screen: auto exposure, bloom, glow, surface views, the curves, colour grading and FXAA.
The C# is `Renderer/Scene/{AutoExposurePass,BloomPass,ToneMapPass,ColorGradingLuts,FxaaPass,SurfaceViewPass}.cs` with their shaders.
`GparamPostEffects.cs` came with renderer-scene-pipeline (`PostEffects`).

## Where it is

- `scene_pipeline`: what ends every picture. `Finish` runs the effects, then the tone map (`tone_map.rs`, `ToneMap.wgsl`), then FXAA if it
  is on and nothing temporal has smoothed the edges.
- `post_tonemap`: the effects `AutoExposure`, `Bloom` (also `Bloom::of_glow`) and `SurfaceView`. `add_effects` gives them to a viewport in
  the order of the game. Those of
  [renderer-post-screenspace](renderer-post-screenspace.md) are among them.
- `ColorLuts`: the tables of colours of a game. `ColorLuts::load` reads them, and `Surroundings::luts` gives them to a viewport together
  with the area. Which of them are used is told by `PostEffects::color_grading`. Whoever reads the GPARAMs (map-lighting) loads them once.

## For the packages that build on it

- `FullScreenPass` is a shader over the whole picture: a list of slots, and then a draw with what is bound to them.
- `PostDraw::found` is what one effect leaves for the next: the state of the exposure (`ExposureState.wgsl`, always bound, and all 0
  without one), the ambient occlusion and the screen's reflections for the surface views, and `is_display` for a picture that no curve
  should change.
- `PostDraw::again` asks for another picture although nothing changed. The C# draws all the time; here a picture is only drawn when
  something may be different. The exposure asks until it stands still, and temporal effects have to do the same.
- `ViewportHandle::drawn` has the names of the effects and what the exposure measured, for the panel of rendering settings.

## Different from the C#

- After a pause without pictures the exposure goes on as if one frame had passed, not the whole pause, which would be a jump.
- Switching the effects off and on again starts the exposure anew.
- The tables of colours are found by the area while drawing. The C# stores their places in the lighting.
- A surface view without ambient occlusion or reflections shows the same as in the C#, but binds no stand-in for them.

## As in the C#

- How the game uses the values of the auto exposure isn't known, nor what most modes of the tone map do. Those are shown without a curve.
- The filters of the bloom are the usual ones. Only what counts as bright and how the levels are added is the game's.
- The auto exposure reads the edge of the picture with a repeating sampler, so that it gets a little of the other side.

## Checked

- `src/post_tonemap/parity_tests.rs`: 48 random scenes with random settings and lightings go through the C# passes and through these, on
  the same software card, each for two frames. The state of the exposure and the names of the effects are the same, and every pixel is
  equal. It also reads tables of colours from TPFs, with files and names that don't fit.
- `tests/viewport_host`: pictures go on until the exposure stands still, and then none are drawn.

## Not checked

- Against a game. That needs the lighting of a map, which comes with map-lighting.
- The tables of Bloodborne, which have no DDS header: that part is tested with the textures of that console elsewhere, not with a table.
- Where a card runs out of memory: the bloom is left out then, and so are FXAA and the grading.

Fixtures: `parity-app/Generators/RendererPostTonemap.cs`.
