# Fog

The C# references are `Renderer/Scene/{VolumetricFogPass,DistanceFogPass,FogVolumeSettings}.cs`,
`FogVolumeRenderableProxy` and `FogVolumeMaterial`.

## Map fog

`crates/sb-render/src/scene_pipeline/fog` reads the active map's post effects. The scene copies the opaque
depth before applying distance or volumetric fog. Orthographic views skip these passes.
The logarithmic volume uses the sun's cascades and map lights. An analytical continuation can extend its
integral past the final slice.

Transparent FLVER materials sample the same volume. Keep the height-density curves in `FlverFog.wgsl`
and `FogParams.wgsl` in sync. Both level off below the starting height so transparent surfaces and the
opaque background agree.

## Local fog volumes

`debug_primitives/fog.rs` packs `FogVolumeSettings` and the box transform for the FVB material.
The shader clips its ray against opaque depth, including when the eye is inside the box. A wire box provides
the selection target. Height and colour maps are optional. The interval and shadowing fields are retained
for compatibility with the C# settings.

## Checks

`cargo test --locked -p sb-render --test scene_pipeline --test flver_shaders` covers distance and volume
passes, disabled and orthographic views, and the model shaders. See [fog checks](../packages/renderer-fog.md)
for the FVB and material capture cases.
