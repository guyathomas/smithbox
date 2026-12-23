# Map Editor tools and game port: work packages (2 of 2)

Continues [map-maptools.md](map-maptools.md) (features §3, formats §4, parity rules §5, per game §6, dead code §7).

## 9. What comes from other areas

| Need | From |
|---|---|
| MSB with by-name field access; NVA, NVC, NVM, NGP, MCP, MCG; EDGE, MFR, WALL, NOJUMPWALL, AITH | `map-msb-*`, `map-fmt-nav`, `map-fmt-misc` (map-map-2.md §6); the Havok survey lists the same formats as `havok-fmt-*`, so assign each once |
| `MapUniverse`, containers, dirty flags, selection, `MapPlacement`, saving | `map-session` |
| Undo actions, including the generic Ent*/Prop* ones and DisplayGroupEdit | `map-actions` |
| Banks and their undo actions (Navigation*, MfrEdit, EdgeEdit, WallPaint) / (CollisionEditor, FallProtection) | `map-companion-banks` / `map-havok-banks` |
| Tool window host, shortcuts, `MapTargetPicker` | `map-shell-ui`, `map-list-ui` |
| NR/ER placement rules (`NrPlacementFilter`, `NrPatternSites`, `ConnectCollisions`) | `map-placement-rules` |
| Shared Havok geometry: `Havok.Shared` views, `CollisionGeometry`, `NavMeshEdit`; builders (compressed mesh, MOPP, hulls, extern mesh, mass, nav volume) | `havok-geometry-read`; `havok-geometry-build` (map-havok-2.md) |
| 3D view: picking with depth, gizmo on a custom target, translucent triangle, line and icon overlays, camera control, depth pass | the renderer area (map-renderer.md). Below: **renderer-view** |
| BC encode/decode, colour shift | `visual-texture-codec` |
| Loaded params with undo (`AddParamsAction`) | `param-edit-core` |
| Effects, animation playback, game link, camera clips | `visual-fx-viewport`, renderer area, `core-game-link`, `core-preview-tools` |

**The reverse direction.** `map-companion-banks` holds `NavigationBank`, `NvmBank` and `NgpBank`, whose documents are the types here (`NavigationMap`, `NvmMap`, `NgpMap`, `NavigationReader`),
and `map-havok-banks` uses `CollisionEditorShapes`. So the pure packages `maptools-nav-model`, `maptools-nav-nvm`, `maptools-nav-ngp` and `maptools-collision-geometry` must not depend on the banks; the banks depend on them.
Put these in crates of their own (suggested: `sb-nav`, `sb-recast`, `sb-collision`) without any app types.

**UI rules.** Text fields commit on blur or Enter, not on Escape; dialogs with several inputs apply by their button only (CLAUDE.md). Only one tool may hold viewport clicks: starting one stops the other
(`NavigationTool.StopVertexEdit`, `CollisionEditorTool.StopEditing`), and hiding a tool releases them. Send overlays and brush previews to the renderer as buffers, not JSON.

**Verification words.** *Linked*: add the C# files to `tauri/parity` with `<Compile Include>`, build synthetic inputs there, write byte or JSON fixtures, compare in Rust; no game files needed.
*Unit*: Rust tests of execute, undo, redo. *Manual*: the user checks against the C# app; give them the steps. `src/Smithbox.Tests` has no test for this area.

## 10. Packages

Contents, notes and checks of each package are here. Where dependencies, order or crates differ, `packages.tsv` and
`architecture.md` §14 are right.

Line counts are C# lines. Files are under `Tools/` unless noted. Every live file is in exactly one package. The Navigation and port cuts were made from the type references between files, so they have no cycles.

### Navigation (29,448 lines)

**maptools-recast**: backend, hard, common. DotRecast.Recast 2026.3.1 as crate `sb-recast`, only what `NavigationGenerator.cs` l. 285-345 runs through `RcBuilder.Build(..., config, solid, false)`: heightfield, triangle rasterising and walkable marking, the three span filters, compact heightfield, erosion, convex volume marking (null area), distance field, watershed regions, contours, poly mesh. No tiles, detail mesh or Detour. About 3,500 lines; read `src/native/NavGen/Recast/Source` (3,000-4,000 of its lines apply), but DotRecast is the reference where they differ.
Depends on nothing. Fixtures: heightfields and poly meshes from DotRecast on ramps, stairs, islands, holes and blockers. An existing pure Rust crate may be used only if it passes them exactly.

**maptools-nav-model** (3,513): NavigationProfile, NavigationModel, NavigationReader, NavigationHavok, NavigationTree, NavigationOverlay, NavigationGates, NavigationSetups, NavigationModels. Also define here `NavGenParameters` (from NavigationGenerator.cs) and `NavConnectionState` (from NavigationStitchPlan.cs), which later packages share. Backend, hard, common. Depends: map-msb-core, map-fmt-nav, havok-geometry-read, havok-geometry-build. Linked.

**maptools-nav-rules** (3,217): NavigationValidator, NavigationUserEdges, NavigationCostGraph, NavigationClearance, NavigationBlocker, NavigationVertexEdit, NavigationStitch, NavigationStitchPlan, NavigationVolumeEnvelope. Backend, hard, common. Depends: maptools-nav-model. Linked.

**maptools-nav-nvm** (3,133): NavigationNvm, NavigationNvmBoxes, NavigationNvmModels, NavigationNvmOverlay, NavigationNvmValidator, NavigationNvmVertexEdit, and NavigationFaceAdd, NavigationFaceRemove (they serve both Havok and NVM meshes). The box tree must match byte for byte. Backend, hard, common. Depends: maptools-nav-rules. Linked.

**maptools-nav-ngp** (3,214): NavigationNgp, NavigationNgpModels, NavigationNgpOverlay, NavigationNgpRebuild, NavigationNgpStrips, NavigationNgpValidator, NavigationNgpVertexEdit. Untouched meshes keep their bytes; rebuild order decides IDs. Backend, hard, niche. Depends: maptools-nav-rules. Linked.

**maptools-nav-generate** (3,537): NavigationGenerator, NavigationTriangles, NavigationSimplify, NavigationLinkGenerator, NavigationRegenerate. Backend, hard, common. Depends: maptools-recast, maptools-nav-rules. Linked with the DotRecast package. Compare topology exactly and positions bit for bit where the maths allows.

**maptools-nav-ui-view** (3,656): NavigationOverlayRenderer, NavigationTool.cs, .Header, .Help, .View, .Links, .Stitch, .Volume, .Check, .Gates, .Models. Full-stack, medium, common. Depends: maptools-nav-rules, map-companion-banks, map-havok-banks, map-shell-ui, renderer-view. Unit, manual.

**maptools-nav-ui-edit** (3,562): NavigationTool.Edit, .FaceAdd, .FaceRemove, .Generate, .Regenerate. Full-stack, hard, common. Depends: maptools-nav-ui-view, maptools-nav-nvm (faces), maptools-nav-generate, maptools-collision-geometry (materials by key, `FitPlane`). Unit, manual.

**maptools-nav-ui-nvm** (2,448): NavigationTool.Nvm, .NvmEdit, .NvmModels. DES, DS1, DS1R. Full-stack, medium, niche. Depends: maptools-nav-ui-edit, maptools-nav-nvm.

**maptools-nav-ui-ngp** (3,168): NavigationTool.Ngp, .NgpEdit, .NgpModels, .NgpRegenerate, .NgpStrips, and the engine NavigationNgpRegenerate (linked). DS2, DS2S. Full-stack, hard, niche. Depends: maptools-nav-ui-edit, maptools-nav-ngp, maptools-nav-generate.

### Collision, walls, light

**maptools-collision-geometry** (4,105): CollisionEditorMesh, CollisionEditorShapes, CollisionEditorNaming, CollisionBoxSubtractor, CollisionMeshSimplifier, CollisionEditorFallShapes, CollisionEditorFallShapesAc6, CollisionFlverReader; plus the static `FitPlane` from CollisionEditorTool. Backend, hard, common. Depends: havok-geometry-build, sb-assets, sb-containers. Linked, for hkp, hk2014, hk2016, hk2018 and hk2019. Also used by the Model Editor (`visual-model-collision`) and the port.

**maptools-collision-ui** (5,042): CollisionEditorTool.cs, .Brush, .Header, .Help, .Material, .Merge, .Subtract, CollisionMaterialOverlay, CollisionEditorCleanup. Includes the Sekiro wall remap. Full-stack, hard, common. Depends: maptools-collision-geometry, map-havok-banks, map-companion-banks, map-shell-ui, renderer-view. Unit, manual.

**maptools-collision-create** (3,421): CollisionEditorCreate, CollisionEditorUserDefined, UserDefinedShapeSettings, CollisionEditorFallProtection. The user-defined point shape is a widget shared with Light Shell. Full-stack, hard, common. Depends: maptools-collision-ui.

**maptools-light-shell** (1,429): `Light Shell/*` (3), DestructionGenerationTool. Full-stack, medium, niche. Depends: maptools-collision-create, maptools-asset-transfer. LightShellFiles linked; the tool manual.

**maptools-edge-walls** (3,127): `Edge Editor/*` (6), WallPaintTool. Sekiro. Full-stack, medium, niche. Depends: map-companion-banks, map-havok-banks, map-shell-ui, renderer-view. EdgeAuthoring, EdgeChecks, EdgeHandles linked; `visual-model-edge-grass` reuses them.

### First person, display groups

**maptools-collision-world** (2,716): FirstPersonCapsule, FirstPersonCollisionReader, FirstPersonCollisionSet, FirstPersonCollisionWorld, FirstPersonController, FirstPersonTriangleTree. Backend, hard, common. Depends: maptools-collision-geometry, map-session. All but CollisionWorld linked: ray hits, and a scripted walk at 60 Hz. The Cutscene Editor's backdrop and the collision colours use the reader and tree too.

**maptools-first-person-ui** (1,942): FirstPersonTool, FirstPersonTool.Walk, FirstPersonMouse, `Camera Record/CameraRecordTool`. Mouse look needs pointer lock, always released on Escape, focus loss or error. Full-stack, medium, common. Depends: maptools-collision-world, core-preview-tools (camera clips), map-shell-ui, renderer-view. Manual.

**maptools-display-groups** (4,298): DisplayGroupTool, DisplayGroupAutoAssign, DisplayGroupFields, DisplayGroupNeighbours, DisplayGroupPresetStore. Full-stack, hard, common. Depends: maptools-collision-world, map-actions, map-shell-ui. AutoAssign, Fields, Neighbours linked; presets JSON fixture.

### Editing

**maptools-query-massedit** (4,796): `Query/*` (4), MsbSearchTool, `Mass Edit/*` (6). Deliver the query engine first: other packages, the FX Editor and the MCP server use it. `MsbDirectWriter` must write what a map save writes. Full-stack, hard, core. Depends: map-actions, map-shell-ui. Match lists and edited MSB bytes from C# on synthetic maps.

**maptools-actions-selection** (3,671): `Actions/*` (9), `Selection/*` (5), MapHistoryTool. Full-stack, medium, core. Depends: maptools-query-massedit (matcher), map-actions, map-shell-ui. Unit, manual.

**maptools-transform** (4,060): `Common/` TranslateAction, RotateAction, ScrambleAction, ReplicateAction, DuplicateAction, DuplicateToMapAction, PullToCameraAction, SnapToFloorAction, AssignCollisionBelowAction, PropertiesActionTool. Full-stack, medium, core. Depends: map-actions, map-shell-ui, maptools-collision-world (only AssignCollisionBelow: do it last), renderer-view (only SnapToFloor's depth pass). Unit, manual.

**maptools-create-prefab** (3,863): CreateAction, CreateAction.Targets, CreateAtPointTool, MassCreateTool, `Prefab/*` (4). Full-stack, medium, core. Depends: map-actions, map-shell-ui, renderer-view, sb-params. Prefab JSON must load both ways between the C# and Rust apps: fixture per supported game.

**maptools-visibility-overlays** (4,411): `Visibility/` EditorVisibilityAction, GameVisibilityAction, LowDetailVisibilityAction, RegionIconTool, ViewportFiltersAction, SessionPreviewTool, SessionPreviewTool.Patterns; MapTileOutlineTool, EnemyAIVisualizationTool, PatrolDrawManager, CompassTool, QuickView, MapRulerTool. Full-stack, medium, common. Depends: map-actions, map-placement-rules, map-shell-ui, map-scene, renderer-view, sb-params. Unit for the rules, manual for drawing.

**maptools-live-preview** (1,341): MapEffectPlayback, MapLightCollector, MapAnimationTool. Renderer, medium, common. Depends: map-scene, map-lighting, visual-fx-viewport, renderer-view, sb-params. Manual.

**maptools-forbidden-regions** (1,580): `Forbidden Region/*` (4). ER. Full-stack, easy, niche. Depends: map-companion-banks, map-shell-ui, renderer-view. MfrBoxMath linked.

### Maps and files

**maptools-browsers-validation** (2,746): ModelSelectorTool, MapListFilterTool, PinnedMapStore, ConnectionsTool, EntityIdentifierTool, VanillaCompareTool, WorldReloaderTool. MapListFilterTool and PinnedMapStore come first (`map-list-ui` shows them). Full-stack, medium, common. Depends: map-actions, map-check-search, map-list-ui, maptools-asset-transfer, maptools-asset-variant (both only for the Model Browser's commands), core-game-link. Unit, manual, JSON fixtures.

**maptools-world-map** (2,999): `World Map/` WorldMapTool, WorldMapLayout, WorldMapTileSet, `Map Info/*` (4). A web canvas. The map info editor has its own undo stack. Full-stack, medium, common. Depends: map-session, map-list-ui, sb-assets, sb-params, visual-texture-codec. MapInfoTexTile linked; tile positions against WorldMapLayout.

**maptools-list-files** (2,953): `Load List/*`, EntryFileListTool, `Parts Token ID List/*`, `AI Thread Info/*`. Tables with add, remove, reorder, toggle, save, revert. Full-stack, easy, niche. Depends: map-session, map-shell-ui, map-fmt-misc, sb-assets. Byte fixtures. A good first UI package.

**maptools-asset-transfer** (2,911): `Map Piece Port/*` (3), `Texture Transfer/*` (4), MapPartTransferTool. Full-stack, medium, common. Depends: map-actions, map-list-ui, sb-assets, sb-containers. MapPieceRename and MapTextureTransferScan linked, written binders as byte fixtures.

**maptools-asset-variant** (3,624): `Asset Variant/*` (10). Shares its panel with the Model Editor. Full-stack, hard, common. Depends: maptools-asset-transfer (MapPieceRename), map-actions, param-edit-core, visual-material-core, visual-texture-codec, maptools-collision-geometry. AssetVariantFork and ObjectVariantFork linked; shifted textures compared decoded, within a tolerance.

**maptools-obj-export** (1,132): MapExtractionTool, MapObjExporter. Full-stack, easy, niche. Depends: map-session, map-shell-ui, sb-assets, visual-texture-codec. OBJ and MTL text for a synthetic FLVER.

### Game port (`Port/` 8,445 + `Tools/Port/` 633)

**maptools-port-core** (3,544): `Port/` MapPort, PortPair, PortConfig, PortGame, PortChecks, PortParamPlan, PortHitFilter, PortTextures, PortTpf, PortTexturesSwitch2, PortFlverEr, PortPieces, PortFlverDs1; `Tools/Port/` MapPortTool, MapPortParams. Also `NrLayoutConfig` (from PortFlverNr.cs) and `PortObjects.AssetParamName`. `MapPort.Create` looks up the pair, so make it a registry the next two packages add to. Full-stack, hard, common. Depends: map-session, map-list-ui, param-edit-core, visual-texture-codec, sb-assets. Manifest JSON fixtures; PortPieces.Convert linked.

**maptools-port-ds3** (2,052): `Port/` Ds3ErMapPort, PortObjects, PortPhysics, PortPhysicsHkp. DS3, BB and DS1R into ER. Backend, hard, common. Depends: maptools-port-core, maptools-collision-geometry, havok-geometry-build. Physics linked.

**maptools-port-ernr** (3,482): `Port/` ErNrMapPort, NrErMapPort, DbntErMapPort, SdtErMapPort, PortErNrGame, PortFlverNr, PortMaterialsNr, PortCollisionNr, PortAssetsNr, PortPiecesSdt. Backend, hard, common. Depends: maptools-port-core, maptools-collision-geometry, havok-geometry-build. FLVER, MATBIN and collision converters linked.

A whole port needs two games' files: the user runs it in both apps and compares the output folders file by file.

## 11. Order

1. No app needed: maptools-recast now; maptools-collision-geometry and maptools-nav-model once havok-geometry-build exists, then nav-rules, nav-nvm, nav-ngp, nav-generate.
2. Once map-shell-ui exists: query-massedit, then actions-selection; transform, create-prefab, list-files, asset-transfer, visibility-overlays, collision-world in parallel.
3. Navigation and Collision UI, display groups, first person, variant, world map, browsers. The port last.

## 12. Coverage check

- **Tools 97,736** = Navigation 29,448 + collision 12,568 (4,105 + 5,042 + 3,421) + light-shell 1,429 + edge-walls 3,127 + collision-world 2,716 + first-person-ui 1,942 + display-groups 4,298 + query-massedit 4,796 + actions-selection 3,671
  + transform 4,060 + create-prefab 3,863 + visibility-overlays 4,411 + live-preview 1,341 + forbidden-regions 1,580 + browsers-validation 2,746 + world-map 2,999 + list-files 2,953 + asset-transfer 2,911 + asset-variant 3,624 + obj-export 1,132 + Tools/Port 633
  + dead 1,488 (WorldMapLayoutTool 82, EntityIdCheckAction 244, MapValidatorTool 136, IrradianceVolumeIdTool 200, MapDataTransferTool 101, `Extraction/*` 725).
- **Navigation 29,448** = 3,513 + 3,217 + 3,133 + 3,214 + 3,537 + 3,656 + 3,562 + 2,448 + 3,168.
- **Port 8,445** = port-core 2,911 (+ 633 in Tools/Port) + port-ds3 2,052 + port-ernr 3,482.
- **NavGen**: dead, except as reading material for maptools-recast.
