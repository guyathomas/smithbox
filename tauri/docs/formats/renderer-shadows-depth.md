# Shadows, rain and maps of the depth (renderer-shadows-depth)

Module `shadows_depth` of `crates/sb-render`: maps of the depth that are drawn from elsewhere than the camera, and what is asked of them.
The C# is `Renderer/Scene/{ShadowCascades,RainOcclusion,SnapDepthPass,IconOcclusionPass}.cs`, `SnapDepth.comp` and `IconOcclusion.comp`.

## How it is used

- `SunShadows` and `RainMap` are in every viewport and need nothing: `Frame::shadows` and `Frame::needs_rain_map` say what is wanted, and
  `FlverShadow.wgsl` reads the maps.
- `SnapDepth::new` and `PointDepth::new` give a pass and a probe. Add the pass in `ViewportOwner::add_passes` and keep the probe. Any thread
  can `ask` it, and gets a channel for the answer. Tell the viewport that something changed, or no picture is drawn.
  - `SnapProbe` (C#: `SnapDepthPass`, for Snap to Floor): where the surface ahead of each group is along the direction. `reach` tells how
    far a group reaches from its middle, for putting its side on the surface.
  - `PointProbe` (C#: `IconOcclusionPass`, for the icons of regions): which points of the picture aren't hidden.
- `StraightView` is a view without perspective along any direction, with its depth reversed.

## Decided

- **One frame.** The C# puts draws in a queue that is drawn a frame later, so it draws the rain map and that for snapping three times, with
  another small texture for draws that come late. Here a list is filled and drawn in the same frame.
- **A question has one answer**, through a channel. The C# keeps the latest result with a tag for the caller to compare. Who asks again
  before the next picture takes the first question back.
- Buffers for questions are made for each. They are small, and a new question doesn't wait for the answer before it.

## Different from the C#

- When there is no memory for a map it is reported once, and tried again with another size.
- With perspective or not is told by the projection, and only without it are shadows fitted around the focus.

## As in the C#, though it could be better

- A group finds nothing if something is right behind it that another group is to be put on, since only the nearest surface is in the map.

## Checked

- `src/shadows_depth/parity_tests.rs` against `ShadowCascades.Update`, `RainOcclusion.StartRedraw` and `SnapDepthPass.Start` for random
  views, settings and groups (`parity-app/Generators/RendererShadowsDepth.cs`), and the layout of what the shaders read.
- `tests/shadows_depth.rs` with a card in software: a floor and a roof. What is in the maps, when the rain map is drawn again, which
  surfaces groups find, and which points are hidden.

## Not checked

- Nobody else has read it yet, and it has never run on a real graphics card. How long a map with 4 parts of 2048 texels takes there isn't
  measured.
