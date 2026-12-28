# Shadow maps and depth queries

`crates/sb-render/src/scene_pipeline/depth` implements the depth passes. The C# references are
`Renderer/Scene/{ShadowCascades,RainOcclusion,SnapDepthPass,IconOcclusionPass}.cs`,
`SnapDepth.comp` and `IconOcclusion.comp`.

## Depth maps

`Frame::shadows` and `Frame::needs_rain_map` select the maps for the frame. `projection.rs`
fits the sun's cascades using the camera projection and the orthographic focus distance.
`shadows.rs` draws them into a reversed-depth atlas. The top-down rain map can be reused until
the caster list changes or the camera crosses the central area.

## Map tools

- Submit a `SnapDepthRequest` through `ScenePipeline::snap_depth` with the groups, direction,
  surface filters and exclusions. A private projection covers up to 256 groups. `face_distance`
  calculates the group's reach from its bounds. The reduction uses the nearest visible surface,
  so overlapping groups can obscure a more distant target.
- `IconOcclusion::test` checks up to 4096 icon positions against the viewport's depth.
  The five samples allow a partly visible icon to remain pickable. Readback is asynchronous.
  Selected regions keep their wireframes.

## Checks

`cargo test --locked -p sb-render --lib scene_pipeline::depth` checks projection, splits and texel alignment.
`cargo test --locked -p sb-render --test scene_pipeline` exercises both maps, hidden collision, exclusions,
reach and icon visibility. See [depth tools](../packages/renderer-shadows-depth.md) for map integration.
