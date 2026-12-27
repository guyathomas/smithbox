# Fog (renderer-fog)

The fog of a map: the volumetric one of Sekiro and later, the plain one of Demon's Souls and Bloodborne, and the boxes of fog that a map
has at some places. The C# is `Renderer/Scene/{VolumetricFogPass,DistanceFogPass,FogVolumeSettings}.cs`, `FogVolumeRenderableProxy` and
`FogVolumeMaterial`, with `VolumetricFog`, `DistanceFog` and `FogVolume` of the shaders.

## Where it is

`crates/sb-render/src/fog`:

- `VolumetricFog` and `DistanceFog` are passes that every viewport has. They do what `MapLighting::post_effects` says, in Game mode, after
  what is opaque is drawn and before what is transparent. The first uses the shadows and the clusters of lights, so it is added after them.
- `FogBox` puts a box of fog into a scene. Its marker, which can be clicked, is `Marker::FogVolume`.

## For the packages that build on it

- **map-lighting** fills `VolumetricFog` and `DistanceFog` of the post effects from the GPARAMs.
- **map-scene-dressing** (or whoever places the boxes) makes one `FogBox::shape` for all boxes and a `FogBox` for each, with
  `FogBoxSettings` from the row of "FogVolume ParamEditor". The height map and the colour map are handles of textures. The box takes them
  when they are loaded.
- A shader that draws something transparent gets its share of the fog with `FogInFront` of `FogInFront.wgsl`, as the models do.
- `PrimitiveProxy` now takes any `ProxyLook`, for something with the shape of a `Primitive` and a shader and record of its own.

## Different from the C#

- **Transparent models have the same fog as what is behind them.** In the C# their part of the fog behind the volume grows without an end
  below the height where the fog begins. For opaque things the C# takes the curve of the game's shaders, which levels off. Here both do.
- The lamps in the fog come from the clusters of lights where their range isn't made larger, so a map with many of them costs less.
- Without memory for the volume there is no fog. The C# would fail.
- Two numbers of a box that the C# reads and doesn't use aren't there: how strong shadows are, and every how many steps the fog is lit.

## As in the C#

- How the game makes fog of its numbers is only known for how thick it is by the height. The rest are readings that look right.
- An orthographic view has no fog, because it has no eye.
- The boxes have no shadows.

## Checked

- `src/fog/parity_tests.rs`: 40 random scenes with shadows, lamps and boxes go through the C# passes and shaders and through these on the
  same software card. The plain fog and most boxes are equal to the last bit, and the volumetric fog differs by about 0.1 % at most.
- `tests/flver_model.rs`: a box takes its textures when they are loaded, and lets go of them.

## Not checked

- Against a game. That needs the lighting of a map, which comes with map-lighting.

Fixtures: `parity-app/Generators/RendererFog.cs`.
