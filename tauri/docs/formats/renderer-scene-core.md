# renderer-scene-core

Module `scene_core` of `crates/sb-render`: what a viewport
draws, and in which order. The C# is `Renderer/Scene/{SceneRenderer,RenderScene,Renderable,IDrawable}.cs` and
`Renderer/Structs/{RenderKey,InstanceData,PickingResult}.cs`.

## What is there

- `SceneResources`: the graphics card's memory that all viewports share (geometry, instances, grass, materials, bones, textures),
  the samplers and the pipelines. One for each graphics card.
- `RenderScene`: the renderables of one viewport, in two sets (scene and overlay). `add`, `remove`, `update`, `picked`,
  `show`, `toggle`, `list_view`, `list_shadow_casters`, `list_depth_casters`, `shadow_caster_signature`, `request_wireframes`.
- `DrawList`: the draws of one pass in batches. `record` draws a `Part`: all, opaque, transparent, screen effects.
- `scene_changes()`: how other threads change a scene. The thread that draws a viewport owns its scene.
- `InstanceData` (96 bytes, the same as in the C#) and `InstanceData.wgsl`.

A frame: `ChangeQueue::run`, fill the lists (each once), `SceneResources::update`, `DrawList::record`.

## Decided

- What a click finds is one u32: the set in the 2 highest bits, then the slot. `InstanceData` has room for one. `picked` compares the
  age of the slot, so a slot that was given out again selects nothing. Clear the picking target to `u32::MAX`, because 0 is a
  renderable.
- A list has its own copies of pipelines and buffers, so what happens to the scene later doesn't change it.
- `SceneResources::update` submits its copies itself, under a lock. In the encoder of a frame another viewport could submit first.
- One or two draws are recorded directly, more with multi-draw from a buffer. With batches of 24 that took 0.26 ms for 24,000 draws
  instead of 1.86, with batches of 1 it was slower.
- Changing a bind group makes wgpu bind all groups above it again, among them the large texture tables. So grass, which has
  instances of its own, is sorted apart.
- What the loops over all renderables read is kept apart from the rest: 1.4 to 1.8 ms for 100,000 instead of 3.8 to 9.4.

Times with 100,000 renderables (release, software card, busy machine): the list of a view 3.3 ms with 9,400 drawn, 11 to 15 ms with
94,000. Four shadow lists 7 to 40 ms.

## Different from the C#

- No limit on batches. The C# leaves out everything past 1,000 without a word. `Viewport_Limit_Buffer_Indirect_Draw` isn't used.
- Draws with equal keys are in the order of their slots. `List.Sort` isn't stable, so they can change places and flicker there.
- Pipelines are numbered in the order they come, not by hash code. Shadow and depth lists are sorted by their own pipelines.
- Changes stay in the order they were sent. The low-priority queue of the C# can run newer ones first.
- Whether something can glow is stored with it, not asked in each frame.
- Pipelines of the wireframe view are made on other threads. Until one is there the mesh is drawn as always.

Left out: frames in flight, fences, command lists, delayed disposal, the transfer queue, Tracy, `IDrawable`, `CastRay`, `Compact`,
`UseDirect`, and statistics that are always 0.

## Bugs of the C#

- Draws past 1,000 batches vanish.
- The renderable of the depth prepass never sets `cSelectables`, and `CreateMesh` doesn't reset it, so a box can select an unrelated
  object.
- The outline of the selection gets no filter and no draw groups.
- The number of the geometry buffer is cut to 8 bits in the sort key.
- A slot that was picked can be given out again before the answer is read.

## Not checked

- One reader who hadn't written it compared it with the C#. `ToggleDrawFilter` and `SetDrawFilter` were missing, and are there now. Nothing drew
  wrongly, also with 2,000 random changes. That is one reader, where each package before this one had two to four.
- Only read in the C#, not compared by a fixture: `SubmitBatches`, the budgets of the upload queue, `IsLoading`, the order of slots,
  when wireframe pipelines are made.
- DX12, Metal, any real card, and what happens without memory for the arguments of the draws. On DX12 the first instance of an
  indirect draw is only right with wgpu's indirect validation on, which is the default (wgpu-hal 31.0.1, `dx12/device.rs`).

## For the packages that build on it

- The caller sets groups 0 (the view) and 6 (what is picked). Call `record` once in a pass, and leave out passes of empty parts.
- Copy the depth after `Part::Opaque` even if `Part::Transparent` is empty, since the fog reads it. Copy the colour only if
  `Part::ScreenEffects` isn't empty.
- While `Ran::is_loading`, keep the last picture.
- Free the instances of a renderable in the change that removes it. Flush the geometry before a `Load` is dropped.
- Connect `ChangeSender::wake_with` to `Viewport::changed` through a `Weak`. `start_load` doesn't wake. The queue of a hidden viewport
  isn't emptied.
- Particles have 192 bytes per instance: fill `Instances` by hand.
- The tables of lights, lightmaps and light volumes belong to renderer-lighting, in slots of `SceneResources::materials`. The lights
  change in every frame, so each viewport needs its own.
- `SharedGroups::texture_version` goes to `TextureTables::has_changes`, which says whether the picture is out of date.

Fixtures: `parity-app/Generators/RendererSceneCore.cs`.
