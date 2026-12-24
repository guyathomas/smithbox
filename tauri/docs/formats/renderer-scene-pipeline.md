# renderer-scene-pipeline

Module `scene_pipeline` of `crates/sb-render`: how a scene becomes a picture. The C# is
`Renderer/Scene/{SceneRenderPipeline,SceneTarget,SceneDepth,SceneColor,RenderMode,RenderProfile,PostProcessChain}.cs` and
`Renderer/Structs/{SceneParam,SceneLighting}.cs`.

## What is there

- `ScenePipeline`: one for each viewport, owned by the thread that draws it. `draw` makes a picture, `pick` says what is under the
  cursor. `add_pass` and `add_effect` take what later packages bring. Without any it draws what Editor mode shows.
- `FrameInput` and `Frame`: what a frame is made of, and what follows from it (features of the mode, lightings, sun, background,
  whether there are shadows and rain).
- `SceneParams` (`sceneparam`) and `LightingSet` (`lightingSets`): what shaders are told. `SceneParams.wgsl`, `SceneLighting.wgsl` and
  `SceneTextures.wgsl` are for including.
- `ViewLayout` (one for a card), `ViewGroup` and `ViewTextures`: group 0, with the textures that are drawn in the frame itself.
- `SceneTarget`: what the scene is drawn into. `scene_targets`, `overlay_targets`, `picking_targets` and `depth_state` are for the
  pipelines of meshes.
- `ScenePass` and `PostPass`: what shadows, rain, fog and light clusters are, and what effects over the whole picture are.
- Data that other packages fill or read: `MapLighting`, `PostEffects`, `LightingProfile`, `RenderProfile`, `SceneLight`. They were
  planned for renderer-lighting and renderer-post-tonemap, but a frame can't be described without them.

The order of a frame is in the documentation of the module.

## Decided

- **Seven groups.** 0 is the view, 1 instances, 2 textures, 3 cubes and volumes, 4 materials, 5 samplers, 6 bones. The group for
  picking is gone.
- **Picking** draws once more around the cursor, into 9 × 9 pixels of `Rg32Uint` (the entity, and how many pixels it may be away) with a
  depth. The C# has every shader compare its pixel with the cursor and write to a buffer. There two pixels that are drawn at the same
  time can come between each other. A shader for picking needs an entry point that returns the two numbers. `pick` waits for the
  answer, so call it for clicks and not in each frame.
- **Textures of the frame** (depth, colour, shadow map, rain map, fog) are in group 0. In the C# they are in the table of all textures.
  wgpu would have to make the whole table again when one of them changes, and it can't hold depth.
- **The cursor** isn't in `SceneParams`, so that what follows it begins 16 bytes earlier than in the C#.
- **Overlay:** drawn over the finished picture with a depth of its own and the projection without jitter. Its shaders give colours as
  they are shown. The constant 97 (`LINEAR_OUTPUT`) tells a shader that it draws into the scene.
- **Effects** use two textures in turn, which are only there once one is needed. Two that only add light can wait for the tone map.
- What has no memory is left out: an effect, the copy of the colour, the overlay. Only without memory for the target `draw` gives false.

## Different from the C#

- A click finds an entity at once, not some frames later.
- Of lines that are equally far away, the one nearest to the cursor is hit.
- Without passes for them the fields of shadows, rain, fog and light clusters are 0.
- Of a map's lights, light volumes and lightmaps, the tables are given in `FrameInput::tables`. `None` is what `UseMapLights` and
  `UseIrradianceVolumes` are when false.

## Checked

- `src/scene_pipeline/parity_tests.rs` against the real `SceneRenderPipeline.UpdateSceneParameters` for made-up settings, games, lightings
  and lights: all of `SceneParams` that no pass owns, all lighting sets, the background and the jitter. Also where each field begins, the
  defaults of the lighting and its effects, the tables of the games, and the times of day.
- The structs in WGSL against what is written for them.
- `tests/scene_pipeline.rs` with a card in software: the order, the copies, the overlay, passes, effects, jitter, another size, and a
  click on each pixel.

## Not checked

- Nobody else has read it yet. The packages before it had one to four other readers.
- The chain of effects and the order of the passes were only read in the C#, not run there.
- With a map's lighting the finished picture isn't as in the C#: the tone map only has what Editor mode needs. Exposure, curves and
  grading come with renderer-post-tonemap.
- DX12, Metal and any real card. `pick` uses a viewport that begins left of and above its target, which all three allow.

## For the packages that build on it

- Shadows, rain and snapping look from elsewhere: make a `ViewGroup` with `ScenePipeline::lighting` and `SceneParams` of their own. Group 0
  of the view can't be used while one of its textures is drawn.
- A pass fills the fields that belong to it in `prepare`, together with the texture in `ViewTextures`.
- The C# draws the volumetric fog and the distance fog over what is opaque: that is `after_opaque`.
- `Frame::shadows` and `Frame::needs_rain_map` say whether the maps are needed. `Frame::can_glow` is known after `prepare`.
- The lights of a map have more than a `SceneLight`: a colour for highlights and another width of the cone. That is left to
  renderer-lighting, with the tables.
- The names of files, the hours and the sources of the values in `GparamLighting` belong to who reads the GPARAMs, and the tables of
  colours to renderer-post-tonemap.
- `Matrix4x4.CreateLookAt` is only needed for looking from the sun, so it isn't in `sb_io::numerics` yet.

Fixtures: `parity-app/Generators/RendererScenePipeline.cs`.
