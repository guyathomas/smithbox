# map-lighting: what lights the maps in Game mode

`ed-map/src/lighting` and `ed-map/src/scene/light.rs`. C#: `GparamLightingBank`, `DrawParamLightingBank`, `IrradianceVolumeBank`, `LightProbeGridBank` and
`DolLightmapBank`.

## Where

- `lighting/` works the light out, without a graphics card:
  - `gparams.rs`: the light at a time of day from the GPARAMs of a map: the weather first, then its own, then those of all maps. `mod.rs` has `MapLight::of`
    and which map lights a view with several (`lighting_map`).
  - `draw_params.rs`: the same for Demon's Souls, from its draw params. `PartLighting` has the light of the parts that name another row than the view has.
  - `volumes.rs`: the light volumes of Elden Ring, Nightreign and Armored Core VI: which box has which, and the bakes for a time of day.
  - `probes.rs` and `lightmaps.rs`: the light probes and the lightmaps of Dark Souls III and Bloodborne.
- `scene/light.rs` has what a viewport shows of it. `SceneLight` and `LitPlaces` are read with the picture of the project. `LightFiles` (`light_files.rs`) has the files that the
  viewports of a project share, which are read on other threads. `Light` loads the textures and keeps the tables for the shaders.

## For other packages

- [renderer-rendering-tool](renderer-rendering-tool.md): `MapLight` has the file and the weather that were used, and where each value is from (`sources`). `rendered_fields(game)` are the
  fields of a GPARAM that change something. `DrawParams::chosen` has the rows that light the view.
- script-gparam-viewport: `MapLight::of` takes a function that gives a GPARAM by its name, so an edited one can be put in place of the stored one.
- maptools: `volume_of` says which volume a region shows and how the game finds it. `BakedVolumes` has those of a map, and `AreaLightmaps::atlas_ids` the shared
  lightmaps of a model.
- Nothing is shown of the lights in light files yet (`LightTables::lights`): that is for maptools-live-preview.

## Different on purpose

- Each viewport has its own tables of volumes and lightmaps, so two viewports can show different maps.
- The textures of light probes have half the precision of the C# ones, because not every graphics card can blend between more exact ones.
- With the wrong names in a file (`_GIIV12_`) there is no volume, as in the C#. Files are read again after saving, but the lightmaps of an area aren't.

## Tests

`cargo test -p ed-map --lib light`. The light of made-up GPARAMs of four games at several times of day, that of draw params, the volumes of regions, the bakes and
the records of probes are compared with the C# (`parity-app/Generators/MapLighting.cs`). With a real device: volumes that follow the time of day and their
region, lightmaps of single and shared pieces, probes, and the parts of Demon's Souls with their own light. No map of a real game was opened.

## To check with real files

- In Game mode a map of each game is as bright and has the same colours as in the C# program, at noon and at night, and in other weather.
- Rooms in Elden Ring are lit by their volumes. Moving the time of day changes them without a flash.
- Map pieces of Bloodborne have their baked shadows.
