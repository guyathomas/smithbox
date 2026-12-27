# maptools-obj-export: map parts as an OBJ

Crate `ed-maptools`, module `obj_export`, and `ui/src/editors/map/obj-export/`: the tool Map Extraction. C#:
`Tools/Data Transfer/{MapExtractionTool,MapObjExporter}.cs`.

## Where

- `parts.rs` finds the selected parts and the files of their models. A selected map or folder stands for what is in it.
- `obj.rs` writes the text of the OBJ, `mtl_text` in `mod.rs` that of the MTL.
- `textures.rs` looks for the textures and writes them into `Textures`.
- `map/obj-export/run` is a task that takes its options from the settings `MapEditor_MapExtraction_*`.

## For other packages

`sb_render::resources::StoredFiles` reads a model or textures out of any container without a graphics card, and
`containers_by_name` says where the name of a texture says it is.

## Different on purpose

- C# exports what the viewport has loaded. Here the models are read from their files, so nothing has to be drawn. The textures are looked for
  where the viewport gets them: beside the model, by their names, and in the index of textures. The settings that keep the viewport from
  loading textures don't matter.
- "Centre at Origin" takes the box around the vertices, not the one around the boxes of the models, which is larger for turned ones.
- What was skipped and what went wrong is listed below the result, not only in the log.
- Lines end with a line feed on every system.
- `map_d` is written when a texture is transparent, also if it was first written for another slot.
- Without the data of the Material Editor (Elden Ring and newer with that editor turned off) only textures that the FLVER names itself are found.

## Tested

`tests/obj_export.rs`: the text of a made-up model that is placed four times, against the C# code
(`parity-app/Generators/MaptoolsObjExport.cs`), and exports of a made-up project with textures of two assets. `obj-export.test.ts` tests the page,
`e2e/map-obj-export.spec.ts` an export from opening the project to the files.

## To check with real files

G91 in [what is to verify](../PROGRESS/to-verify.md).
