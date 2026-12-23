# Port map: remaining formats, developer tools, work packages

Part 2 of 2 of the Havok, Behavior and Animation area ([part 1](map-havok.md)). `F/` = `src/Andre/SoulsFormats/SoulsFormats/Formats/`,
`P/` = `src/Smithbox.Program/`. Users were found by whole-word grep of `src/Smithbox.Program`.

## 8. Formats no crate covers

Covered already: BHD5, DCX, BND/BXF, EMEVD, ESD, EMELD, FMG, GPARAM, TAE, LUAGNL, LUAINFO, FLVER0/2, TPF, MTD, MATBIN, BTL, BTAB,
ENFL, PARAM, PARAMDEF, PARAMTDF, and from Andre.Formats `Param.cs`, `BinderArchive.cs`, `Util` (archive keys, BHD dictionary). TPF
console headers are covered except the Switch 2 one.

### 8.1 With a user in Smithbox.Program

"Package" is the one port of each format. Other area maps already package most of them; this list only proves that none is lost.

| Format | Lines | Used by | Package |
|---|---|---|---|
| MSB shared (`IMsb`, `MSB`, `MSBReference`, `MsbBoundingBox`, `Shape`) 1,073; MSBE (ER) 8,553 | 9,626 | Map Editor and everything that reads maps | map-msb-core |
| MSB_NR 8,276; MSB_AC6 7,516; MSB_DB_NT 9,626; MSB2 (DS2) 3,052 | 28,470 | same | map-msb-nr, -ac6, -dbnt, -ds2 |
| MSB3 (DS3) 4,918; MSBS (SDT) 5,352 | 10,270 | same | map-msb-sdt-ds3 |
| MSB1 (DS1, DS1R) 2,961; MSBD (DES) 2,883; MSBB (BB) 3,786 | 9,630 | same | map-msb-bb-des-ds1 |
| FXR (`FXR/`, FXR3 with curves and schema: SDT and later, DS3) | 2,837 | FX Editor, viewport effects | visual-fmt-fxr3 |
| FXR1 (DS1, DS1R; version 2 BB) | 7,238 | FX Editor | visual-fmt-fxr1 |
| FFXDLSE (DES, DS2, DS2S) | 3,550 | FX Editor | visual-fmt-ffxdlse |
| GFX | 1,680 | Texture Viewer (movies, item icon injector) | visual-fmt-gfx |
| FaceGen CTL, EGM, EGT, TRI, util 997; F2TR 349 | 1,346 | FaceGen Editor | visual-fmt-facegen |
| NVA 1,840, NGP 721, NVM 427, MCG 338, NVC 264, MCP 179 | 3,769 | Map Editor navigation tools, map port | map-fmt-nav |
| ACB 682, FVB 455, BTPB 415, GRASS 305, IVINFO 102 | 1,959 | Map Editor; ACB and GRASS also Model Editor | map-fmt-light |
| WALL 366, MSLD 331, MFR 300, AITH 229, EDGE 189, AIP 134, MPW 133, NOJUMPWALL 71, BREAKGEOM 176, BREAKOBJ 128, BREAKOBJ2 128, BreakPieces 88 | 2,273 | Map Editor | map-fmt-misc |
| CLM2 176, HKXPWV 452 | 628 | Model Editor | map-fmt-misc and visual-fmt-sidecar both list these two (and ACB, GRASS, EDGE overlap with the map packages): port once |
| **BHV** | 711 | Behavior Editor (AC6), Time Act Editor | havok-bhv-backend |
| **MQB** | 1,259 | Cutscene Editor (`CutsceneFile`) | havok-fmt-misc |
| **EDD** 539, **ESDDLSE** 484 | 1,023 | ESD Editor (`EsdBank`, merge) | havok-fmt-misc |
| **AstcDecoder** 887, **Switch2Headerizer** 311 (`F/TPF/`) | 1,198 | `P/Port/PortTexturesSwitch2.cs` only | havok-fmt-misc |
| FlverCache | 88 | `FlverResource`, `MapObjExporter`, `CollisionEditorCreate` | none: a buffer pool |
| `src/Andre/Andre.Formats/GameRead` (36 files) | 8,343 | `ProjectVFS`, `ProjectOrchestrator`, `ProjectEntry`, `GameReadGuard`, settings, Time Act slots | core-game-read-formats, core-game-read-havok |

If the scripting or cutscene area's map also claims MQB, EDD or ESDDLSE, keep one.

GameRead note: 10 of its files (2,622 lines: `Hkx*.cs`, `AnibndHkxReader.cs`) parse Havok with their own reader. The port must stay
independent of sb-havok's reader, otherwise the check only confirms its own mistakes.

### 8.2 No user in Smithbox.Program: no port

ONAV 911 (named in a comment only), CCM 405, DRB 3,172, FMB 323, NVVE 379 (GameRead knows the name only), PMDCL 170, PRIB 279, RMB 230;
MSBFA 7,855, MSBN 637, MSBV 6,886, MSBVD 6,942 (AC4/ACV era, not supported games); `Morpheme/` 2,482; all of `Other/` 2,593 (AC4 Zero3,
ACE3 BND0, KF1, KF4, Kuon, MDL, MDL0, MDL4, MWC, Otogi2, PARAMSFO, SOM MDO); `PARAM/Deprecated` 590; `FormatReference.cs` 11 (the program has its
own class of that name); `TPF/SecretHeaderizer` 111; `MountedSoulsFile` 114; `Andre.Formats/Util/NativeRsa` 151 (sb-containers does it).

`F/HKX/` 2,951 (the old hk2010-2014 class) is used only by `P/Utilities/Havok/NewHavokAnimation.cs`, `NewHavokAnimation_SplineCompressed.cs` and
`NewAnimSkeleton.cs`, and nothing constructs those. Neither needs a port. `NewBlendableTransform.cs` (54) **is** used, by the renderer,
cutscenes and combo bake.

## 9. `P/Formats` (907)

- `BreakDataBuilder` 376, `BreakDataGenerator` 330: builds the break list of a map from its parts and collision: BREAKOBJ for DES, DS1, BB,
  DS3; BREAKOBJ2 for DS2; BREAKGEOM for ER and NR. Used by the Map Editor (`DestructionGenerationTool`, `MapActionHandler`, `MapData`).
- `StructParam` 132, `StructCell` 69: DS3's stay params, one struct per file described by a PARAMDEF. Used by the Param Editor
  (`ParamBank`, `ParamDirtyTracker`, `StayParamFieldWindow`).

## 10. Developer tools (`P/Developer`, 6,047)

Shown when `CFG.Developer.Developer_Enable_Tools` is on, except where noted.

| Part | Files | What it does |
|---|---|---|
| Panel | `DeveloperPanel` 248 | tabs below; menu item converts PARAMDEFs to XML; Script tab builds file dictionaries |
| Validators | `Tools/ParamValidator` 319, `MsbValidator` 208, `NvaValidator` 174, `GparamValidator` 172, `BtlValidator` 155, `MismatchData` 26, `Utils/BytePerfectHelper` 16 | reads every file of a kind and writes it back, listing files that differ |
| Generators | `Tools/FileDictionaryGenerator` 125, `Utils/FileDictionaryBuilder` 74, `Tools/MaterialDefinitionDumper` 191 (`{game}_TextureGroups.json`, `_MaterialDefinitions.json`, `_MaterialShaders.tsv`), `WorldMapLayoutGenerator` 272 (`layout_export.txt`), `DokuWikiGenerator` 299 | writes files for the repository or the wiki |
| Viewers | `Tools/ResourceViewer` 83, `TaskViewer` 38 | C# ResourceManager and TaskManager internals: replace by whatever the new services expose |
| Developer Kit | `DeveloperKit` 901, `Data Project/*` 659 | separate window of the `Smithbox.Developer` app: opens the unmodded files of every game (`DEVKIT_DataPath_*`), then validate file dictionary, SpeedTree / grass / edge lists, find Havok objects, strip trees or grass from maps |
| Used by other editors | `Utils/ParamDefHelper` 259, `RowNameHelper` 78, `BytePerfectHelper`, `ThumbnailCapture` 42, `DeveloperFolders` 38 | ParamBank, param row names, map banks, Model Editor thumbnails |

`BytePerfectHelper` is called by 11 Map Editor banks as well, so it belongs in a shared helper.

**No port**: `Utils/CodeStore.cs` 299 (stored snippets), `HavokScratchpad.cs` 171, `MapScratchpad.cs` 112, `Utils/XmlPrettyPrint.cs` 94, and the
hand-run scripts nothing calls: `Scripts/ParamMetadata` 544, `IconLayouts` 277, `GparamExtraction` 131, `FlverMaterialDump` 42.

## 11. Other dead code in the area

- `HE/Utilities/HavokShapeGenerator_hk2014.cs` 609 and `HE/Tools/HavokAliasGenerator.cs` 165: no caller.
- `src/Havok/Classes/Havok.hk2014/Builders/{BVH 258, hkaiNavMeshBuilder 238, hknpCollisionMeshBuilder 409}.cs`: no caller. They are the only users of the
  native `NavGen.dll`, so that DLL needs no replacement.
- `src/Havok/Classes/Havok.hk2019/Builders/NavVolumeBuilder.cs` 663 (AC6 nav volumes): no caller in the program.
- `Havok.Shared/Interfaces.cs` 5: empty marker interfaces. `IHavokMeshStorageShape` and the like are part of `Physics.cs`, which is used.
- `src/Havok/Havok.ClassGeneration`, `ClassDumps`, `Classes/*/Autogen` (about 10,680 files), `GeneratedClassSet`, `IHavokClassSet`: sb-havok reads the type
  registries as data. `Havok.Core`, `Havok.Formats`, `Havok.Files`: ported.

## 12. Work packages

Contents, notes and checks of each package are here. Where dependencies, order or crates differ, `packages.tsv` and
`architecture.md` §14 are right.

Rules for all: backend packages hold no UI state and return results or typed errors; UI packages call them through
commands. Text fields apply when they lose focus (Enter, Tab, click), not on Escape, and not when the click was on Cancel;
a dialog with several fields applies only with its Apply button. All strings come from
`src/Smithbox.Data/Assets/Localization/{English,Chinese}/` (`Havok-Editor-*.json`, `Behavior-Editor*.json`, `Animation-Editor.json`, `Developer*.json`).

"Outside" names what other areas supply. Their maps: map-core (VFS `core-vfs`, project and locator `core-project-model`, undo, edit
state and background save `core-save-undo`, commands `core-app-host`, widgets `core-ui-kit`, code editor `core-code-editor`, Character
Reloader `core-game-link`), map-visual, map-map, map-maptools (its `ext:havok-typed` is `havok-geometry-*` here), map-renderer, map-param.

| Id | Contents | Lines | Needs | Outside |
|---|---|---|---|---|
| havok-doc-model | `HE/Actions` except binder, `HavokFieldCompare`, `HavokFileOutline`, `HavokPropertyCache`, `HavokTreeSearch`, `HavokTypeUtils`, `HE/JSON` | 1,660 | sb-havok | core-save-undo |
| havok-bank | `HavokBank`, `HavokData`, `HavokFileWrapper`, `HavokBinderUtils`, `HavokCategoryMode`, `HavokBinderAction` | 2,583 | doc-model | core-vfs, core-project-model |
| havok-editor-ui | screen, view, view handler, lists, outline, tool view, commands, shortcuts, selection | 4,089 | bank | core-ui-kit |
| havok-properties-ui | `HavokPropertyView`, `HavokPropertyDecorators` | 2,224 | editor-ui, behavior-core | core-ui-kit |
| havok-behavior-core | symbols, animation index, file index, scan, validator, cloner, bookmarks, name tables, diff, change index | 3,417 | bank, sb-scripts (TAE) | |
| havok-behavior-ops | `HavokBehaviorOperations*` but merge; registration, state template and template planners; templates | 3,908 | behavior-core | |
| havok-behavior-merge | `HavokBehaviorMerge`, `_Merge`, `HavokBehaviorMergeTool` | 3,040 | behavior-ops, editor-ui | |
| havok-behavior-views-ui | the view files of 3.2 | 3,739 | editor-ui, behavior-core | |
| havok-behavior-actions-ui | `HavokBehaviorActionsView*` | 2,524 | behavior-views-ui, behavior-ops | |
| havok-node-graph | `HavokStateMachineGraphView`, `BhvGraphWindow` | 1,742 | behavior-actions-ui, bhv-ui | graph widget |
| havok-behavior-scripts | script index, annotations, check, hover, completion, `HavokScriptView`, `HavokEventView_Scripts` | 2,292 | behavior-views-ui | HKS decompiler, Lua 5.2, core-code-editor |
| havok-behavior-tools | Search, Changes, Bookmarks, Problems, Templates, Variable Assignment, Mass Edit, their planners | 4,559 | behavior-ops, editor-ui | map mass edit operators |
| havok-behavior-viewer | `BE/Viewport`, `HavokBehaviorPoseLayers` | 1,312 | behavior-core, anim-codec | renderer, core-composition |
| havok-bhv-backend | `BHV.cs`, `BE/{Data,Utils,Actions,Framework}` | 2,766 | sb-containers, sb-params | core-vfs |
| havok-bhv-ui | `BE/GUI` but graph, `BE/Tools`, screen | 2,977 | bhv-backend | core-ui-kit |
| havok-anim-codec | spline decoder, encoder, layout; clip writer; quantized codecs; per-SDK animation views | 4,968 | sb-havok | |
| havok-anim-clip | `EditableClip`, operations, layers, time map, IK, constraints, retarget | 3,010 | anim-codec | |
| havok-anim-session | `AE/Data`, `AnimationEditActions` | 2,624 | anim-clip, sb-scripts | core-vfs, core-save-undo |
| havok-anim-editor-ui | screen, view, character and clip lists, clip tool, export check, tool window | 2,834 | anim-session | core-ui-kit |
| havok-anim-timeline-ui | timeline, curves, bones, selection sets | 3,206 | anim-editor-ui | canvas widget |
| havok-anim-tools-ui | `AE/Tools` but FBX, retarget map table | 2,877 | anim-editor-ui | |
| havok-anim-fbx | `Utilities/Interchange`, `HavokInterchange`, `FlverInterchange`, `AnimationFbxTool` | 1,846 | anim-clip, anim-editor-ui, sb-assets | visual-fbx (the FBX file format) |
| havok-anim-viewport | viewport window, controls, overlay, bone gizmo | 1,732 | anim-editor-ui | renderer |
| havok-geometry-read | physics and nav mesh views, `CollisionGeometry`, per-SDK `Physics`, `Primitives`, `NavMeshEdit`, codecs | 2,889 | sb-havok | |
| havok-geometry-build | `Havok.Shared/Builders`, per-SDK shape builders, `HE/Utilities` collision helpers | 4,463 | geometry-read | param-bank (HitMtrlParam) |
| havok-fmt-misc | MQB, EDD, ESDDLSE, ASTC decoder, Switch 2 texture header | 3,480 | sb-io, sb-assets | |
| havok-break-data | `P/Formats/BreakData*` | 706 | geometry-read | map-fmt-misc, map-session |
| havok-dev-tools | `P/Developer` minus the dead files | 4,377 | | core-ui-kit, the formats it validates |

Ids in "Needs" drop the `havok-` prefix. `P/Formats/StructParam.cs` and `StructCell.cs` go with `param-bank`, and so do the parts of
`RowNameHelper` it uses. `Renderer/Animation/*` stays with the renderer and calls `havok-anim-codec`.

**Order.** Start in parallel: doc-model, anim-codec, geometry-read, bhv-backend, fmt-misc. Then bank, anim-clip, geometry-build, and
bank -> behavior-core -> behavior-ops. UI packages wait for core-app-host and core-ui-kit.

### 12.1 Verifying

- **Formats**: a generator in `tauri/parity/Generators`, fixture + JSON, byte comparison (tauri/README.md).
- **Backend logic**: the source files under `P/Utilities/{Havok,Fbx,Interchange}` need little of the program (`StudioCore.Renderer` types in seven of them,
  `StudioCore.Application` in one), so the parity project can link the sources with small stand-ins. For behaviors, construct small
  graphs with the C# classes, run the C# operation, save both and compare bytes. Encoder output depends on float order: compare bytes for
  the encoder, and a tolerance only where the C# uses `Math`/`MathF` trigonometry.
- **Existing tests** (`src/Smithbox.Tests`): `ProjectFileLocatorGoldenTests` covers the Havok file lists; `UndoStackTests`, `LuaCompileTests`,
  `EditorConditionsTests` are related. There are none for the behavior, animation or collision code.
- **Baselines needing game files** (user runs them): behavior validator reports nothing on vanilla ER, NR and DS3; AC6 `.bhv` 0 errors and 434 warnings.
- **UI**: nobody but the user launches the program; hand over a checklist.

### 12.2 Cannot be ported as it is

- Character Reloader (`CharacterReloaderTool`, packaged as `core-game-link`): writes to a running game's memory through Windows APIs. Keep as a Windows-only module.
- Oodle (KRAK DCX): proprietary DLL, needed to save ER, NR, DB, AC6 binders; sb-containers loads it.
- HksDecompiler and MoonSharp are .NET libraries: a decompiler port (the Lua editor needs it too) and a Lua 5.2 interpreter crate replace them. The
  check depends on 5.2 rules, so do not use 5.4.
- imnodes, ImGui draw lists and the Vulkan viewport: replaced by web widgets and the new renderer.
- Resource and task viewers: tied to C# managers.

## 13. Coverage of the scope

| Folder | Lines | Where (`havok-` dropped) |
|---|---|---|
| `HE/` | 36,988 | doc-model 1,660; bank 2,583; editor-ui 4,089; properties-ui 2,224; behavior-core 3,417; behavior-ops 3,908; merge 3,040; views-ui 3,739; actions-ui 2,524; node-graph 941; scripts 2,292; tools 4,559; viewer 420; geometry-build 818; dead 774 |
| `BE/` | 6,725 | bhv-backend 2,055; bhv-ui 2,977; node-graph 801; viewer 892 |
| `AE/` | 14,081 | anim-session 2,624; editor-ui 2,834; timeline-ui 3,206; tools-ui 2,877; fbx 808; viewport 1,732 |
| `P/Utilities/Havok` | 7,164 | anim-codec 2,658; anim-clip 3,010; fbx 831; dead 665 |
| `P/Developer` | 6,047 | dev-tools 4,377; dead 1,670 |
| `P/Formats` | 907 | break-data 706; `param-bank` 201 |
| `src/Havok`, hand-written | 31,414 | sb-havok has Core, Formats, Files; anim-codec 2,310; geometry-read 2,889; geometry-build 3,645; dead: section 11 |
| Uncovered formats | section 8 | all listed there |
