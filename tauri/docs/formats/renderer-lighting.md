# The light of a map (renderer-lighting)

Module `lighting` of `crates/sb-render`: the tables that shaders read a map's lights, light volumes and lightmaps from, and the light
clusters of a view. The C# is `Renderer/Scene/{SceneLight,SceneLightTable,LightClusterPass,IrradianceVolumeTable,LightmapTable}.cs`,
`Renderer/Structs/IrradianceVolumeData.cs` and the shaders `LightClusters.comp`, `LightClusters.glsl` and `MapLight.glsl`.

How a map is lit at a time of day (`GparamLighting.cs`) and what differs between the games (`GparamProfile.cs`) came with
renderer-scene-pipeline, as `MapLighting` and `LightingProfile`.

## How it is used

1. Make one `MapLightTable`, `LightVolumeTable` and `LightmapTable` for a `SceneResources`. They are slots of its materials.
2. Who reads the map (map-lighting) fills them: `MapLight::record` for the lights, those nearest to the camera first, a
   `LightVolumeRecord` for each light volume, coarse ones first, and a `LightmapRecord` for the lightmap of each part.
3. `FrameInput::tables` gets their places: `MapLightTable::range`, `LightVolumeTable::volumes` and `LightmapTable::start`.
4. Each viewport adds a `LightClusters` to its `ScenePipeline`. It has to be before passes that read the clusters, such as fog.
5. Shaders include `SceneLights.wgsl`. `MapLightsAt` and `LightVolumesAt` give what may reach a point. The shader still has to test the
   range and the bounds.

A `LightmapEntry` gives its place in the table back when it is dropped. `LightmapBinding` finds the entry of a part by its material.

## Decided

- **The clusters have a buffer of their own**, binding 7 of group 0. In the C# they are among the materials. wgpu doesn't let a shader write
  to a buffer while the same dispatch reads it through another binding, and another viewport may replace the buffer of the materials between
  two steps of a frame. `SceneParams` therefore has no `light_cluster_start`.
- **The matrices are inverted on the processor**, as WGSL can't.
- The layout of the materials is now also for compute shaders.

## Different from the C#

- The tables are written with the next frame, and their counts are right at once. The C# waits until the card has the data.
- A lightmap is written when it is added and not with the whole table once in a frame.
- Shaders ask for a list and go through it in one way, whether it is of a cluster or the whole table.

## Checked

- `parity-app/Generators/RendererLighting.cs` runs `LightClusters.comp` for 6 random views with 24 lights and 8 light volumes. The
  clusters list the same. Up to 3 of some ten thousand entries of a view may differ, for lights that just touch a cluster.
- The bytes of 200 random lights, the layouts of the entries, and what is in the table of lightmaps after 60 random steps are as in the C#.
- The structs and the entries in the shaders against what is written for them.
- `tests/lighting.rs`: with 900 lights and 200 volumes a shader finds the same in the lists as in the whole tables, for each pixel of a
  picture. Also with more than a cluster holds, with exactly as many, in a parallel view and with the clusters switched off.

## Not checked

- Nobody else has read it yet, and it has never run on a real graphics card. How much faster the clusters make a picture isn't measured.
- `MapSpotCone`, how light falls off in a cone, was only read in the C#. The pictures of renderer-shaders-flver-base will compare it.
