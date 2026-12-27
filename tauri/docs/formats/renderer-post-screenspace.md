# Effects on what is on the screen (renderer-post-screenspace)

Ambient occlusion, reflections of the screen, temporal anti-aliasing and light shafts, all between the scene and the end of a picture (see
[renderer-post-tonemap](renderer-post-tonemap.md)). They are drawn in Game mode, each with a setting of its own.
The C# is `Renderer/Scene/{SsaoPass,SsrPass,TaaPass,LightShaftPass}.cs` with `Ssao`, `Ssr`, `Taa` and `LightShaft` of the shaders.

## Where it is

`crates/sb-render/src/post_screenspace`: `AmbientOcclusion`, `ScreenReflections`, `TemporalSmoothing` and `LightShafts`, each with one
shader for all of its steps. `post_tonemap::add_effects` puts them in the order of the game: the first three before the light is measured,
and the shafts after it.

## For the packages that build on it

- `ScreenSpace.wgsl` of `scene_pipeline` goes from a pixel back to the scene: the distance of a stored depth, its place in the world, and
  the normal that the models wrote. `Frame::clip_to_world` and `Frame::depth_parts` are what it needs. The fog needs the same.
- `StepParams` holds the numbers of an effect with several steps. `FullScreenPass::with_targets` draws to more than one texture.
- `PostDraw::depth` is the depth of what is opaque, and `PostDraw::pass_on` leaves the picture as it is where there is no memory for an
  effect.
- `Again::take_change` tells whether a picture is drawn because something changed, or only because an effect asked for it.
- A preview that wants no temporal anti-aliasing leaves `TemporalSmoothing` out. The C# has a switch for that.

## Different from the C#

- **The temporal anti-aliasing comes to rest.** The C# draws all the time. Here a picture that doesn't change is drawn again until so many
  frames were mixed that nobody sees the next one, which is about 80 with the numbers of Elden Ring. Then it stands still.
- **The light shafts look the right way.** The C# takes -z for where the camera looks, but its camera looks along +z. So it fades the
  shafts out when the camera turns to the sun, and shows them when it turns away. Here it is the other way round, as the names of the
  numbers say.
- Without memory for its textures an effect is left out. The C# would fail.

## Maybe wrong in the C#, and the same here

- `SceneRenderPipeline` finds the yaw of the camera, for a Light1 that turns with it, with the same -z. Whether that light then comes from
  the wrong side needs a look at the game: the models of characters in Elden Ring have such a light.

## As in the C#

- How the game uses the numbers in its files isn't known for any of the four. They are readings that look right.
- The first level of the smaller pictures for rough reflections is made of all pixels, and the others only of a few each.
- An orthographic view has no reflections and no shafts, because it has no eye.

## Checked

- `src/post_screenspace/parity_tests.rs`: 28 random scenes, two frames each with a camera that moves, go through the C# passes and through
  these on the same software card. Reflections, temporal anti-aliasing and shafts are equal to the last bit. The ambient occlusion is, too,
  but for a few scenes where it differs by less than 1 %. The shafts are compared with the camera that looks along -z.
- `tests/viewport_host`: with temporal anti-aliasing a change is followed by 80 more pictures, and then by none.

## Not checked

- Against a game. That needs the lighting of a map, which comes with map-lighting.

Fixtures: `parity-app/Generators/RendererPostScreenspace.cs`, which shares `parity-app/PostPictures.cs` with that of the tone map.
