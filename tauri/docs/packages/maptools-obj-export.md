# Map Extraction

The Map Editor writes selected models to Wavefront OBJ with a companion MTL and optional textures.
Selecting a folder or map includes the parts inside it. Selecting a part as well only exports it once.

The Tools panel has one Map Extraction entry. Both `map/extraction` and `map/obj-export` open it.
The panel in `ui/src/editors/map/obj-export` uses the existing `MapEditor_MapExtraction_*` settings.
Each view keeps its own progress, cancellation and export report.

## Saving

- `map/extract/selection` returns the selected object IDs and the destination after filename cleanup.
  The confirmation dialog shows this path and asks whether to create new files, replace existing files or cancel.
- `map/extract/export` verifies the selection and path before starting. Only an explicit replacement request allows an overwrite.
  The original `map/obj-export/selected` and `map/obj-export/run` commands remain available to callers.
  The latter can only create new files in an existing directory.
- `ed-maptools/src/extraction/output.rs` stages the OBJ, MTL and textures together on the destination volume.
  Cancellation discards the staged work. Publication checks each target and refuses symbolic links.
  An interrupted replacement restores previous files and retains backups if a restore fails.
  Files outside the exported set, including other files in `Textures`, stay in place.

## Geometry and materials

`obj_export/parts.rs` locates the selected models. The export uses live viewport transforms,
FLVER data and texture sources when available. It can reopen the exact binder entry if the CPU mesh
has been released. Hidden or unloaded models can also be read directly from project files using
`sb_render::resources::StoredFiles`.

Centre at Origin uses the combined viewport bounds when all parts have them. Otherwise it uses the
transformed vertices of all exported parts. `extraction/wavefront.rs` streams the geometry and
writes material references with line feeds on all platforms. It shares vertex and normal transforms
with the parity adapter in `obj_export/obj.rs`.

Texture lookup checks the displayed source, model containers, common textures, locations inferred
from texture names and the project index. Material Editor definitions supply additional texture names
when available. PNG export checks decoded alpha and writes `map_d` for transparent albedo maps.
DDS export preserves source data. Skipped parts and conversion warnings appear in the report.

## Verification

The references are `Tools/Data Transfer/MapExtractionTool.cs` and `MapObjExporter.cs`.
`tests/obj.rs` covers a loaded selection. `tests/obj_export.rs` compares output with
`parity-app/Generators/MaptoolsObjExport.cs` and tests a file-backed project with textures.
The output unit tests cover concurrency, cancellation, conflicts, rollback and symbolic links.
`obj-export.test.ts` exercises the panel and `e2e/map-obj-export.spec.ts` checks the files it writes.

Real-file verification is tracked as G91 in [what is to verify](../PROGRESS/to-verify.md).
