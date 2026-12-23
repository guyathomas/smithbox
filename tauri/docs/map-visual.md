# Port map: Model, Material, Texture, FX, FaceGen and Projectile editors

Survey of the C# for the Rust + web UI port. Paths are relative to `src/Smithbox.Program/Editors` unless they start
with `src/` or `Assets/` (= `src/Smithbox.Data/Assets`). Line counts are `wc -l`.

- This file: rules shared by the area, Model Editor, Material Editor, all work packages.
- [map-visual-2.md](map-visual-2.md): Texture Viewer, FX, FaceGen, Projectile, `Utilities/{Fbx,Character}`, missing formats.

| Folder | Lines | Rust today |
|---|---|---|
| Model Editor | 36,882 | FLVER0/2, GX lists, edge geometry in `sb-assets`; nothing of the editor |
| Material Editor | 15,679 | MTD, MATBIN in `sb-assets` |
| Texture Viewer | 16,384 | TPF and the PC/PS3/PS4 headerizer in `sb-assets` |
| FX Editor | 33,320 | none, formats included |
| FaceGen Editor | 7,904 | param rows via `sb-params` |
| Projectile Editor | 5,565 | param rows via `sb-params` |
| Utilities/Fbx, Character | 2,749 + 2,452 | none |
| Renderer/FX, Texture Manager/Shoebox | 870 + 1,575 | none |

## 1. Rules shared by the six editors

**Availability** (`Common/EditorRegistry.cs`, `Common/EditorConditions.cs`). Each editor also has a per-project switch
(`Enable<Name>Editor`, `EnableTextureViewer`).

| Editor | Games |
|---|---|
| Model, Material, Texture | all |
| FX | DES, DS1, DS1R, DS2, DS2S, BB, DS3, SDT, ER, AC6, NR |
| FX playback in *other* editors | DS3, SDT, ER, AC6, NR (`SupportsFxPlayback`) |
| Projectile | the FX list; needs the Param Editor enabled |
| FaceGen | DES, DS1, DS1R, BB, DS3, SDT, ER, NR; needs the Param Editor enabled |

**Views.** Model, Material, Texture and FX have a view handler (`*ViewHandler.cs`): several views, each with its own
selection and undo stack, docked windows, "Add/Close View". FaceGen and Projectile have one view.

**Bank.** Each editor has `<X>Data` (per project, holds `PrimaryBank`, metadata, caches) and `<X>Bank` (files keyed by
VFS entry, read lazily). File lists come from `Project.Locator.*Files`. Never list folders directly.

**VFS layers.** `Project.VFS.FS` is merged (project over game), `ProjectFS` is the mod folder, `VanillaFS` the game. Reads
use FS, writes ProjectFS, vanilla comparison VanillaFS. A bhd and bdt are written together (`WritePair`).

**Saving.** Serialize on the main thread, compress and write on a worker (`BackgroundSave`, `SaveJob`). Mark clean only
when the write is done *and* the edit version has not moved (`EditState.BeginSave` / `ClearIfUnchanged`), so an edit made
during a save stays unsaved. Materials use `UndoEditState`: undoing to the saved state makes the file clean, redoing to it
does not. Each screen's File menu has "Allow Unmodified Save" and "Allow Automatic Save" where shown below.

**Untouched data keeps its bytes.** The binder is re-read at save time and only edited entries are replaced. Entry order,
IDs, flags and compression are kept. This is the most important compatibility rule of the area.

**Undo.** Drags and typing replace the last uncommitted action (undo it, then execute the new one) until the widget is
released, so one gesture is one step. Port that as begin/update/commit on the property command, not as one step per event.

**Text fields.** Apply on deactivation (Enter, Tab, click away), not on Escape; a click on Cancel skips the commit; dialogs
with several inputs apply only from their button (CLAUDE.md).

**Reflective property editing.** Model and Material property panels walk C# types by reflection; metadata JSON is keyed by
C# full type name (`SoulsFormats.FLVER+Dummy`). Rust needs a descriptor per struct (field name exactly as in C#, kind,
get/set by path) that carries the C# type name. Mass Edit, Search, Data Transfer, FlverDiff and vanilla compare all read
the same descriptors, so build them once in `visual-model-core`.

**JSON.** Files are written by System.Text.Json, indented by two spaces, with PascalCase names unless noted. Readers on
both sides accept `1` and `1.0`, and escaped or raw non-ASCII. Read with `#[serde(default)]`, and keep unknown fields.

**Settings** persist by field name: `src/Smithbox.Program/Application/Settings/{ModelEditor,MaterialEditor,TextureViewer,
FxEditor,FaceGenEditor,ProjectileEditor}Settings.cs`. Keep the names; enums are stored as ints, so new values go last.

**Cross-editor commands** (`EditorCommandQueue`, parsed in `*CommandQueue.cs` or the screen):

| Command | Handled by |
|---|---|
| `model/load/<file>/<Character\|Asset\|Part\|MapPiece>[/<mapId>/<modelFilename>]` | Model (DS2 falls back to the map's container) |
| `model/select/<dummy\|node\|mesh\|material>/<index>` | Model |
| `material/select/<material path>` | Material |
| `texture/view/<file>/<texture>` | Texture |
| `fx/select/<id>` (waits until the bank is indexed) | FX |
| `facegen/select/<param>/<id>` | FaceGen |
| `projectile/select/<param>/<id>` | Projectile |

Sent out: `file/select/<path>`, `map/load/<map>`, `map/select/<map>/<part>/Part`, `param/select/-1/<param>/<row>`.

## 2. Model Editor

### 2.1 Data model

`ModelBank` (Data/ModelBank.cs) has MapPieces, Characters, Assets, Parts, Collisions and Models, from
`Locator.{MapPieceFiles,ChrFiles,AssetFiles,PartFiles,CollisionFiles}`; `AddAsset/AddCharacter/AddMapPiece` add files
made after setup.

- `ModelContainerWrapper`: one binder. `ModelWrapper`: one FLVER with its sidecars.
- `ModelContainer`: the loaded model as Entity objects (Dummies, Materials, Nodes, Meshes, Skeletons, sidecar objects), its
  drawables, parked state and live preview. `UpdateFLVER` rebuilds the FLVER's lists from the objects before a save, save
  check or park. In Rust keep one editable document and send the scene deltas; do not copy the Entity/drawable coupling.
- `MeshSourceIndices` maps each mesh to its submesh in the stored file, so unsaved meshes can be drawn from the preview.

**Container kind** (after stripping `.dcx`): `flver`, `flv`, `hkx` loose; `mapbhd`, `hkxbhd`, `tpfbhd` BXF; `*bnd` BND. The
bdt path is `Path.Replace("bhd","bdt")`. DES, DS1 and DS1R are BND3/BXF3, the rest BND4/BXF4.

**Map ID from the path**: `parts[3]` for ER, AC6, NR, DB_NT, DB (`/map/m30/m30_00_00_00/..`); the bare filename of
`parts[3]` for DS2/DS2S (one mapbhd holds all of a map's pieces); `parts[2]` otherwise.

**DES** models are FLVER0, converted to FLVER2 on read and back on save (`Utils/Flver0Converter.cs`); what FLVER2 cannot
hold (header, compression, layout lists per material) is remembered beside the model. If no FLVER is named after the
model, the binder's only FLVER is used (`am_f_0000_l` holds `AM_F_0000.flver`).

**Sidecars** are matched by name on read and written back only to the file they came from:

| Kind | Where | Notes |
|---|---|---|
| CLM2, HKXPWV | the same binder | |
| ACB | DS2 | one per binder, owned by the model named as the binder, else the first; never for `.mapbhd` |
| GRASS | SDT, ER, AC6, NR | can be made in SDT mapbnd, ER/NR mapbnd or geombnd, AC6 geombnd (`GrassBuilder.AddToBinder`) |
| EDGE | SDT objbnd | `e{number}.edge`, binder ID 1300, Flag1, Zlib |
| EDGE of map pieces | SDT `/map/{MapID}/{MapID}.edgebhd` + `.edgebdt` | read-only; placed relative to the collision part of the same number, from the MSB |
| Collision HKX | in the binder, named as the model or `_h` (DS2S) | geombnd games: `{asset}_{h\|l}.geomhkxbnd.dcx` beside it, preferred LOD with fallback. DS2 collision cannot be read. Layer binders are written too |

### 2.2 Undo, loading, saving

- Undo per view through `ViewportActionManager`; actions implement `IModelHistoryItem` for the History list.
- A model can be loaded in one view at a time. Switching away "parks" a model that has history (objects, history,
  selection), up to `ModelEditor_History_Parked_Limit` (4); saved models are dropped first, then oldest. Loading the same
  model again drops its history. Edits are never lost by dropping, only history.
- Files are read on a pool thread; edits are refused while `IsReading`.
- `CanSave` = dirty, or Allow Unmodified Save. A manual save first runs Save Check (`ModelCheck`, `ModelCheckRules`), shown
  in a non-modal window: errors stop the save, warnings too if the option is set. Autosave and save-on-exit skip it.
- Deleting or reordering nodes, materials, dummies or meshes rewrites every index that points at them
  (`Framework/ModelIndexRemapper.cs`, 713 lines, the riskiest edit code). `ModelReferencePicker` is the index picker.

### 2.3 Features by file

| Feature | File |
|---|---|
| File menu: Save, allow-unmodified, allow-automatic, save-check options, Check Now. Edit: Undo, Undo All, Redo, actions, History. View: windows, tabbed panels, tools | ModelEditorScreen.cs |
| Containers: tabs Characters / Objects or Assets (ER, AC6, NR, DB) / Parts / Map Pieces; load on select or double-click; aliases shown, searched and edited; filter commands `edge:` and `grass:` | GUI/ModelSourceList.cs, Data/ModelSidecarIndex.cs |
| Models of the container, auto-select first entry | GUI/ModelFileList.cs |
| Contents: tree by type, node hierarchy, node names on meshes, per-object visibility, Show/Hide All, Refresh Viewport, drag-drop reorder and reparent, highlight changes from vanilla, reload the model | GUI/ModelContentsView.cs |
| Properties: names internal or community, type column, mesh fields, auto-open nodes, multi-select edit, list +/-, vector and colour widgets, reference links, texture preview and export (`<project>/output`), GX item decoding | GUI/ModelPropertyView.cs, Framework/ModelPropertyDecorators.cs |
| Viewport filters: dummies, dummy IDs, bones, bone names, EDGE points, labels for the selection only | Framework/ModelViewportFilters.cs |
| Shortcuts | Framework/ModelShortcuts.cs |
| Add, Duplicate, Delete, Frame, Go to in List, Pull to Camera, Move Up/Down/Top/Bottom, Reparent | Tools/Actions/* |
| Gizmo transform of dummies, nodes, meshes | Actions/MeshTransformAction.cs, Framework/ModelTransformNode.cs |

Tools (GUI/ModelToolWindow.cs, by category):

| Tool | What it does | File |
|---|---|---|
| History | undo list, jump to a step, kept (parked) models: Load, Forget | Tools/ModelHistoryTool.cs, Framework/ModelHistory.cs |
| Search | query language over the loaded model or every model in a tab; cancel; send to Mass Edit | Tools/Search/* |
| Mass Edit | Find by conditions, then steps (set, offset, ... or delete), preview, one undo step | Tools/MassEdit/* |
| Used By | map parts that use the model; loose name match; project only | Tools/ModelInstanceFinder.cs |
| Dummy | select by query or same ID; offset or set values for the selected dummies or a query's | Tools/ModelDummyTool.cs |
| Grass Builder | builds a GRASS file from chosen meshes | Tools/Grass Builder/* |
| EDGE Editor | draw, split, delete and duplicate chains; Fix, Fix All; create the file | Tools/Edge Editor/* |
| Collision | Edit (shapes, brush), Material (paint, overlay, legend), Create (from FLVER meshes, simplify, preview, dynamic), Replace Materials (High/Low) | Tools/Collision Editor/* |
| Variant | asset variants (`AssetVariantPanel`, Map area) | Tools/ModelVariantTool.cs |
| Display Rotation, Animation | display only | Tools/ModelDisplayRotationTool.cs, ModelAnimationTool.cs |
| Character Preview | equipment and mask toggles | Tools/ModelCharacterPreview.cs, ModelMaskToggler.cs |
| Data Transfer | From Model, Export, Import, OBJ tabs | Tools/Data Transfer/*, Tools/Model Export/*, Framework/ModelDataTransfer.cs |
| Vanilla Compare | Modified / Added / Removed; revert or restore one property, object or the model | Tools/ModelVanillaCompareTool.cs, Framework/{FlverDiff,ModelVanillaCompare}.cs |
| Scale Character | model root's context menu; see map-visual-2 §5 | Tools/Character Scale/* |
| Asset Browser, Grid, Rendering, Resource Monitor | shared tools, not in this area | Common/Tools, Viewport/Tools, Renderer/GUI |
| Render Snapshots, Material Oracle | developer only | see `visual-model-snapshots` |

### 2.4 Files that must stay compatible

- **Data Transfer** (fields included): `{"Format":"SmithboxModelData","Version":1,"Game",..,"SourceModel",..,
  "Dummies":[..],"Materials":[{"Name","MTD","Textures":[..],"GX":{"TerminatorID","TerminatorLength",
  "Items":[{"ID","Unk04","Data":base64}]}}]}`. Bones are stored by name, colours as ARGB int arrays. Default folder
  `<project>/output`.
- **Metadata** `Assets/MODEL/{CLM2,EDGE,FLVER,GRASS,HKXPWV}/*.json`: `{Type, Fields:[{Field, Name, Description, ParamRef,
  DummyRef, NodeRef, MeshRef, MaterialRef, IsMeshData}]}`; `Assets/FLVER/{Core,Enums,GX_Item_Descriptors}.json`.
- **Snapshots** `Assets/Snapshots/{GAME}.json`, output `<folder>/{GAME}/Current|Previous`, older runs to `.archive/{game}`.
  CLI: `--render-snapshots DES,DS1R|all --snapshot-root <dir> [--game-data <file>]`.

## 3. Material Editor

### 3.1 Data, saving

- `MaterialBank`: MTDs and MATBINs per binder (`Locator.MTD_Files`, `MATBIN_Files`). Short-name lookup goes in load order (by
  path, devpatch last, later wins; a MATBIN beats an MTD). `GetDefinition` gives the renderer its `MaterialDefinition` from the
  shader tables (DES `g_LightingType` 0 is Unlit; BB `GXFlver_Col` is Unlit, tinted by g_DiffuseColor x Power).
- Save rebuilds the binder in the editor's file order and renumbers 0..n-1; unchanged files keep their bytes; a new file
  takes the first file's flags and compression. MTD in DES, DS1 and DS1R is BND3. A binder holding a material with an *Error*
  finding is not saved at all.
- `InsertFile`, `RemoveFile`, `RenameFile` keep the binder's path style (`WithShortName`).
- MATBIN keys (`Utils/MaterialKeys.cs`): Adler-32 of the UTF-16LE string without terminator, for SourcePath, `Param.Name`
  and `Sampler.Type`. Editing the text updates the key in the same undo step (`MatKeyedTextChange`).
- Undo per view with `UndoEditState`. After edits settle for 350 ms, models that use the material reload in the viewports
  (`Framework/MaterialPreview.cs`).

### 3.2 Features by file

| Feature | File |
|---|---|
| File: Save, options. View: tools, live preview | MaterialEditorScreen.cs |
| Tabs MTD and MATBIN, binder list, export modified as JSON | GUI/MaterialContainerList.cs |
| Material list: add from template, duplicate, rename, delete, revert, import/export, clipboard, vanilla status | GUI/MaterialFileList.cs, Data/MaterialTemplates.cs, Actions/MatFileActions.cs, MatVanillaActions.cs |
| Shader path, params by type, samplers, textures; list +/-; Fix buttons for findings; Revert per value; copy and paste entries | GUI/MaterialProperties.cs, MaterialPropertyInput.cs, MaterialValueInputs.cs, Utils/MaterialEntries.cs |
| Compare with vanilla, Revert, Restore | GUI/MaterialComparePanel.cs, Data/MaterialVanilla.cs |
| Shader panel: what the shader expects, Add Missing | GUI/MaterialShaderPanel.cs, Utils/MaterialShaderInfo.cs |
| Texture links: thumbnail, pick, open in the Texture Editor, copy name | GUI/MaterialTextureLink.cs, Data/MaterialTexturePreviews.cs, MaterialTextureIndex.cs |
| Search and mass edit (every binder of the tab, or one) | Tools/MatSearchTool.cs, Utils/MaterialQuery.cs |
| Used By (scan models), Shader Information, Check | Tools/MatUsedByTool.cs, MatShaderTool.cs, MatCheckTool.cs |
| Material Merge: three-way, from another project, loose files or JSON; additions, removals, conflicts mine/theirs | Tools/MatMergeTool.cs, Utils/MaterialMerge*.cs |
| In-Game: loaded materials, reload, send on save, then nothing / ReloadWorld / QuitOut / ReloadCharacters, history, send vanilla (ER, NR, AC6) | Tools/MatInGameTool.cs, MatReloader.cs |
| Data Transfer (Tools menu) | Tools/MatDataTransfer*.cs |

Check codes: Empty_Shader_Path, Empty_Source_Path, Param_Type_None (Error), Param_Value_Mismatch (Error), Param_Empty_Name,
Param_Duplicate, Texture_Empty_Type, Texture_Duplicate, Stale_Key, Sampler_Empty_Type, Sampler_Duplicate.

### 3.3 Files that must stay compatible

- `"Format":"Smithbox Material"`, Version 1: `{Kind: "MTD"|"MATBIN", Name, ShaderPath, SourcePath, Description,
  Params[{Name, Type, Bool|Ints|Floats}], Samplers[{Type, Path, Unk14}], Textures[{Type, Extended, UVNumber,
  ShaderDataIndex, Path, UnkFloats}]}`.
- `"Smithbox Material Set"` v1: `{Materials[{Binder, Key, Material}]}`. `"Smithbox Material Entry"` v1 (clipboard):
  `{Kind, List: Params|Samplers|Textures, Param|Sampler|Texture}`.
- Caches in `<project>/.smithbox/Project/Material/`: `Usage.json {ScannedAt, Containers, Flvers, Uses{name:[use]}}` and
  `Textures.json {ScannedAt, Containers[], Names{name:int[]}}`; stale when a project file is newer.
- `Assets/MATERIAL/{MTD,MATBIN}/*.json`; `Assets/Material Reloader/{AC6,ER,NR}/*.json`; `Assets/Material Definitions/{GAME}.json`
  with suffixes `_TextureGroups _TextureInputs _Blends _Details _Magma _Water _Fur _Metallic _UvSets _Overlays
  _DetailStacks _ColorAdjust _EmissiveMasks _GeneratedBlends _ChrCustomize _Paint _Laser _FurMasks`. The renderer reads
  these; the parser belongs to the renderer area, the material core calls it.

## 4. Work packages

Contents, notes and checks of each package are here. Where dependencies, order or crates differ, `packages.tsv` and
`architecture.md` §14 are right.

Every `.cs` file in the scope matches exactly one package (checked with a script against the file list). `Needs` lists
package ids and crates; **S:** marks shared services of other areas:

- **S:base** project, VFS, locator, aliases, settings, localization, background save, undo stack, command queue
- **S:ui** docking views, tool sections, lists, property grid, pickers, dialogs, clipboard
- **S:view** the 3D viewport, scene, resource manager, texture upload, gizmos, camera, environment, animator
- **S:param** Param bank, row actions, field inputs; **S:map** map tools reused here; **S:havok** `Havok.Shared` builders and
  clip codecs; **S:link** GameLink (attach, AOB scan, remote calls)

A package that needs S:view can finish its backend and UI against a stub; only the drawing waits.

### 4.1 Formats (crate `sb-assets`, or a new `sb-fx` for the three effect formats)

| Id | Files (`src/Andre/SoulsFormats/SoulsFormats/Formats`) | Lines | Difficulty, priority | Needs |
|---|---|---|---|---|
| visual-fmt-fxr3 | FXR/ | 2,837 | hard, core | sb-io |
| visual-fmt-ffxdlse | FFXDLSE/ | 3,550 | hard, common | sb-io |
| visual-fmt-fxr1 | FXR1/ | 7,238 | hard, common | sb-io |
| visual-fmt-gfx | GFX/ | 1,680 | medium, common | sb-io |
| visual-fmt-facegen | FaceGen/, F2TR.cs | 1,346 | medium, common | sb-io |
| visual-fmt-sidecar | CLM2.cs, GRASS.cs, EDGE.cs, ACB.cs, HKXPWV.cs | 1,804 | easy, core | sb-io |

Verify: a generator per format in `tauri/parity/Generators`, bytes and values compared.

### 4.2 Model

| Id | Files (`Model Editor/`) | Lines | Difficulty, priority | Needs |
|---|---|---|---|---|
| visual-model-core | Data/ except the two collision files, JSON/, Utils/, Enums/, ModelUniverse, Framework/{ModelEntityTypeCache, ModelPropertyCache, ModelTransformNode} | 5,197 | hard, core | visual-fmt-sidecar, sb-assets, sb-containers; S:base |
| visual-model-edits | Actions/ except Collision/Edge/Grass, Tools/Actions/, Framework/{ModelIndexRemapper, ModelHistory, ModelReferencePicker} | 3,967 | hard, core | visual-model-core |
| visual-model-ui-lists | ModelEditorScreen, GUI/{ModelEditorView, ModelSourceList, ModelFileList, ModelContentsView, ModelToolWindow, ModelViewportView}, Framework/{ModelViewportFilters, ModelShortcuts, ModelCommandQueue, ModelViewHandler, ModelSelection} | 4,396 | hard, core | visual-model-edits; S:ui, S:view |
| visual-model-ui-props | GUI/ModelPropertyView, Framework/ModelPropertyDecorators | 2,234 | hard, core | visual-model-edits, visual-texture-codec; S:ui |
| visual-model-check-diff | Framework/{FlverDiff, ModelVanillaCompare, ModelCheck, ModelCheckRules}, GUI/ModelSaveCheckWindow, Tools/{ModelVanillaCompareTool, ModelHistoryTool} | 2,976 | medium, common | visual-model-edits |
| visual-model-search-massedit | Tools/Search/, Tools/MassEdit/ | 4,336 | medium, common | visual-model-edits |
| visual-model-transfer-export | Framework/ModelDataTransfer, Tools/Data Transfer/, Tools/Model Export/ except CollisionMaterials, Tools/{ModelInstanceFinder, ModelDummyTool} | 2,999 | medium, common | visual-model-edits; MSB for Used By |
| visual-model-edge-grass | Tools/Edge Editor/, Tools/Grass Builder/, Actions/{ModelEdgeEditAction, ModelGrassEditAction} | 3,501 | hard, niche | visual-model-ui-lists; S:map (EdgeAuthoring, EdgeHandles, EdgeChecks), S:view |
| visual-model-collision | Tools/Collision Editor/, Tools/Model Export/CollisionMaterials, Data/{ModelCollisionFiles, ModelCollisionTemplate}, Actions/ModelCollisionAction | 3,684 | hard, common | visual-model-ui-lists, sb-havok; S:havok, S:map (CollisionEditor*), S:view |
| visual-model-preview-tools | Tools/{ModelCharacterPreview, ModelMaskToggler, ModelAnimationTool, ModelDisplayRotationTool, ModelVariantTool} | 1,005 | medium, niche | visual-model-ui-lists; S:view, S:map (AssetVariantPanel) |
| visual-model-snapshots | Tools/{ModelRenderSnapshotTool, RenderSnapshotAutomation, MaterialOracleTool, CaptureDisplay, IAutomatedCapture} | 1,604 | medium, niche | visual-model-ui-lists; S:view |
| visual-character-scale | Utilities/Character/, Tools/Character Scale/ | 3,435 | hard, niche | visual-model-core, sb-havok, sb-scripts, sb-params; S:havok, S:param |

`visual-model-core` and `visual-model-edits` must agree on the document and property-descriptor types first; one agent
should do both in turn, or core should land before edits starts.

Verify: core by round trips and `Flver0Converter` parity (both directions) from a generator; edits by unit tests that
apply, undo and compare bytes, plus index-remapper fixtures from the C#; check-diff, search and transfer by running the C#
on generated FLVERs and comparing findings, matches and JSON; the rest by hand.
`src/Smithbox.Tests/GameData/ModelAndHavokSaveTests.cs` (`Models_OfOneBinder_AreAllWritten`) is the save rule to copy.

### 4.3 Material

| Id | Files (`Material Editor/`) | Lines | Difficulty, priority | Needs |
|---|---|---|---|---|
| visual-material-core | Actions/, Data/ except MaterialMergeProject, Utils/ except MaterialMerge*, Enums/, JSON/ except MaterialReloaderOffsets, Framework/MaterialEditorChecks | 5,163 | medium, core | sb-assets, sb-containers, visual-texture-codec (thumbnails); S:base |
| visual-material-ui | GUI/, MaterialEditorScreen, the rest of Framework/, Tools/{MatCheckTool, MatDataTransfer, MatDataTransferTool, MatSearchTool, MatShaderTool, MatUsedByTool} | 6,713 | medium, core | visual-material-core; S:ui |
| visual-material-merge | Tools/MatMergeTool, Data/MaterialMergeProject, Utils/{MaterialMerge, MaterialMergeSource} | 1,992 | medium, niche | visual-material-core |
| visual-material-reloader | Tools/{MatReloader, MatInGameTool, MatReloadSource}, JSON/MaterialReloaderOffsets | 1,811 | hard, common | visual-material-core; S:link |

Verify: `MaterialJson`, `MaterialChecks`, `MaterialMerge`, `MaterialKeys` and `MaterialQuery` have no editor dependencies, so
link them in a parity generator and compare output exactly. `ScriptAndMaterialSaveTests` has the edit-during-save case.
The reloader is manual only.

### 4.4 Texture, FX, FaceGen, Projectile, Fbx

| Id | Files | Lines | Difficulty, priority | Needs |
|---|---|---|---|---|
| visual-texture-codec | `Texture Viewer/Utils/{TexUtils, DdsDecoder, TextureEncoder, TextureCellPatcher, TextureFormats}` | 1,315 | hard, core | sb-assets |
| visual-texture-core | Data/{TextureBank, TextureData, TextureVanillaCompare}, Actions/{TextureActions, TpfActions}, Enums/, JSON/, Framework/TpfCommands, Tools/{TextureImport, TextureExport, TextureExportModal} | 3,437 | medium, core | visual-texture-codec, sb-containers; S:base |
| visual-texture-ui | TextureViewerScreen, GUI/ except LayoutEditor.*, Framework/{TexCommandQueue, TexShortcuts, TexViewHandler, TexViewSelection, TexViewerZoom} | 3,940 | medium, core | visual-texture-core; S:ui |
| visual-texture-layout | `src/Smithbox.Program/Renderer/Texture Manager/Shoebox/`, Actions/LayoutActions, Framework/{LayoutEditor, IconUsage}, GUI/LayoutEditor.*, Utils/LayoutGeometry | 3,725 | medium, common | visual-texture-core; S:param (IconUsage) |
| visual-texture-gfx-ui | Movie/ except Reloader/, Data/{MovieBank, MovieConfiguration}, Tools/{ScaleformConfigurationTool, ItemIconInjectorTool} | 4,141 | hard, niche | visual-fmt-gfx, visual-texture-layout |
| visual-scaleform-reloader | Movie/Reloader/, Tools/ScaleformReloaderTool | 1,401 | hard, niche | visual-texture-gfx-ui; S:link |
| visual-fx-model | `FX Editor/Model/` except FfxBinders and FfxEffectTable, Curves/ | 4,857 | hard, core | visual-fmt-fxr3, visual-fmt-ffxdlse, visual-fmt-fxr1 |
| visual-fx-core | Data/, Model/{FfxBinders, FfxEffectTable}, Framework/{FxBinderOps, FxResourceFiles, FxResourceImport} | 3,223 | hard, core | visual-fx-model, sb-containers, sb-assets; S:base |
| visual-fx-edits | Actions/, Framework/{FxClone, FxNodeOps, FxSlotOps, FxStateOps, FxProxyOps, FxCompare, FxTemplates, FxNotes, FxFavorites, FxClipboard, FxNames, FxProjectCheck, FxUsage, FxExternalReferences, FxLiveEdit} | 3,223 | medium, core | visual-fx-core; S:param, MSB and TAE for the reference scan |
| visual-fx-ui-list | FxEditorScreen, GUI/{FxEffectList, FxEffectListDialogs, FxEditorView, FxToolWindow}, Framework/{FxSelection, FxViewHandler}, Tools/{FxReferencesTool, FxResourcesTool, FxSearchTool} | 3,675 | medium, core | visual-fx-edits; S:ui |
| visual-fx-ui-tree | GUI/{FxEffectTree*, FxInspector*, FxCurveEditor} | 4,424 | hard, core | visual-fx-edits; S:ui |
| visual-fx-runtime | Runtime/ | 4,976 | hard, common | visual-fx-model |
| visual-fx-viewport | Viewport/, Display/, FxUniverse, Framework/FxPlayback, Tools/FxPreviewTool, `src/Smithbox.Program/Renderer/FX/` | 5,156 | hard, common | visual-fx-runtime, visual-fx-core; S:view |
| visual-fx-merge | Tools/Merge/ | 2,769 | hard, niche | visual-fx-edits |
| visual-fx-reloader | Tools/{FxReloader, FxReloaderTool, FxRestart}, JSON/FxReloaderOffsets | 1,887 | hard, common | visual-fx-core; S:link, Param Reloader offsets |
| visual-facegen-core | `FaceGen Editor/Framework/` except Morpher, Tinter, TextureBuilder | 2,686 | medium, common | visual-fmt-facegen, sb-params; S:param |
| visual-facegen-ui | FaceGenEditorScreen, GUI/ except FaceViewportWindow, Tools/{FaceGenCheckTool, FaceGenLibraryTool, FaceGenRandomiseTool} | 3,080 | medium, common | visual-facegen-core; S:param, S:ui |
| visual-facegen-viewport | Framework/{FaceMorpher, FaceTinter, FaceTextureBuilder}, GUI/FaceViewportWindow, Tools/{FaceGenAnimationTool, FaceGenViewportFiltersTool}, FaceGenUniverse | 2,138 | hard, niche | visual-facegen-core; S:view |
| visual-projectile-sim | `Projectile Editor/Simulation/`, Framework/{ProjectileParams, ProjectileSimulator, ProjectileFormat}, Tools/ProjectileSimulationSettings | 2,772 | medium, niche | sb-params; S:param |
| visual-projectile-ui | the rest of `Projectile Editor/` | 2,793 | medium, niche | visual-projectile-sim, visual-fx-viewport; S:param, S:view |
| visual-fbx | `src/Smithbox.Program/Utilities/Fbx/` | 2,749 | medium, common | none for the file format; `Utilities/Interchange` and S:havok for clips |

Verification per package is in map-visual-2.md with each editor.

### 4.5 Suggested order

1. All of 4.1, `visual-texture-codec`, `visual-fbx`: no shared services needed, fully testable.
2. `visual-model-core` then `-edits`; `visual-material-core`; `visual-texture-core`; `visual-fx-model` then `-core`, `-edits`,
   `-runtime`; `visual-facegen-core`; `visual-projectile-sim`.
3. UI packages, once S:ui exists. Then viewport packages. Reloaders and niche tools last.

## 5. Not ported here

- Formats with no user in the program or tests: FMB, PMDCL, RMB, CCM, DRB.
- Other areas: MQB (Cutscene), EDD (ESD editor), FVB and MSLD (Map), `Switch2Headerizer`, `AstcDecoder` and
  `SecretHeaderizer` (Game Port), the rest of `Renderer/Texture Manager` (IconManager, CachedTexture, texture handles, 1,052
  lines; renderer area).
- Dead code: `ColMatConfig` in `Tools/Model Export/CollisionMaterials.cs` (never used); `ModelToolWindow.DisplayDropdown` (body
  commented out); the commented thumbnail capture in `ModelShortcuts`; the commented Data Transfer block in
  `MaterialToolWindow.Draw` (GUI/MaterialToolView.cs); the commented VanillaBank in `MaterialData`; the "viewport blocked" text for OpenGL.
- Methods with no caller: `ModelEditorUtils.GetContainerTypeFromVirtualPath`, `ModelEditorScreen.FilterButtonBar`,
  `ModelExportTool.GetDefaultCollisionMaterial`, `ModelCollisionFiles.LayerBinderExists`,
  `TexDisplayViewport.{GetRelativePosition, MatchMousePosToIcon}`, `FfxEffectFile.CalledIds`,
  `FxNames.ConfigType`, `FxNodeOps.OwnerList`, `FaceGenModel.SliderValue`, `FbxEuler.FromXyzDegrees`,
  `FbxNode.{AsBool, AsFloatArray, AsIntArray, AsRaw}`. Found by counting identifiers; check with grep before leaving one out.
- `Claude/Documentation/*.md` plans named in C# comments are not in this checkout. The comments themselves are the spec.
  `Documentation/Binary Templates/*.bt` covers FXR1, CLM2, ACB, EDGE and SFXPARAM among others.
