# Map Editor tools and game port

Brief for porting `src/Smithbox.Program/Editors/Map Editor/Tools` (97,736 lines, 224 files), `src/Smithbox.Program/Port`
(8,445 lines, 27 files) and `src/native/NavGen`. This file: features, data model, file formats, per-game rules, dead code.
The work packages and the file coverage list are in [map-maptools-2.md](map-maptools-2.md).

Paths below are relative to `Editors/Map Editor/Tools` unless they start with `src/` or `Port/` (= `src/Smithbox.Program/Port`).
The map editor's core (`Actions/`, `Data/`, `Framework/`, `GUI/`, `JSON/`, `Utils/`, `MapUniverse.cs`, `MapEditorScreen.cs`) is another area;
it's named here only where the tools lean on it. C# comments cite `Claude/Documentation/*.md` and `Claude/Tools/*Survey`: neither is in
the repository, so the comments themselves are the specification. Read them; the class summaries are unusually complete.

## 1. Findings that change the plan

1. **`src/native/NavGen` is dead.** `NavGen.dll` is only imported by `src/Havok/Classes/Havok.hk2014/Builders/{BVH,hkaiNavMeshBuilder,hknpCollisionMeshBuilder}.cs`,
   and nothing calls those. Navmesh generation uses the NuGet package **DotRecast.Recast 2026.3.1**
   (`Smithbox.Program.csproj`), called from one place, `Navigation/NavigationGenerator.cs`. Port that behaviour, not NavGen.
   NavGen's `Recast/Source` is a readable copy of the same algorithms (an older version), and its `bvh/` folder isn't needed at all.
2. **About 17,000 of Navigation's 29,448 lines, and most collision geometry, have no UI or renderer dependency.** They use only
   System.Numerics, SoulsFormats and the Havok class layer, on purpose, so that offline tools could compile them. They can be linked straight into
   `tauri/parity` (`<Compile Include="..\..\src\...">`) to write fixtures without game files or the app.
3. **The Havok typed layer isn't in sb-havok yet** (it has files, values and reflection). The navmesh and collision tools, and the port, all need
   `src/Havok/Havok.Shared` (`Interfaces.cs`, `NavMeshEdit.cs`, `CollisionGeometry.cs`, `Physics.cs`, `Builders/`), `src/Havok/Classes/Shared`
   and the `Manual`/`Builders` folders per class set. The Havok area owns it (map-havok.md §7); it is the largest blocker here.
4. **MSB access is by reflection** (property name paths such as `Unk1.CharaInitID`, `EntityGroupIDs[3]`). Query, Search, Mass Edit, Select All, Display Groups,
   Prefabs, Port and Entity IDs all depend on it. The Rust MSB types need a by-name field API that keeps the C# property names, order, types and enum names.

## 2. How the tools fit together

- `GUI/MapEditorView.cs` (l. 60-290) owns one instance of each tool per view, and calls the `Update()`/`OnGui()` ones each frame (l. 337-364).
  `GUI/MapToolWindow.cs` lists them by category. `Framework/MapShortcuts.cs` dispatches shortcuts by focused window. An action class has up to four
  entry points: `OnShortcut`, `OnContext` (context menu), `OnMenu` (Edit menu), `OnToolWindow`. All of them must exist in the web UI.
- `MapEditorView.CanUse()` gates decide per game whether a tool is listed (§6). Text comes from
  `src/Smithbox.Data/Assets/Localization/{English,Chinese}/Map-Editor-Tools-*.json` (`{"Entries":[{"Key","Text"}]}`; tooltips have the suffix `_TT`).
  Reuse those files and keys as they are. Some older tools have literal English strings in the C#; add keys for them.
- **Tools window order** (category: tools):
  - General: Ruler, History, Visibility (tabs Viewport Filters, Low Detail, Editor Visibility, Display Groups), Session Preview
  - Search & Edit: Search (Local, Global), Mass Edit
  - Authoring: Collision, Navigation, Light Shell, Destructibles, Walls (SDT), Edges, Forbidden Regions, Map Lists (Load, Entry File, Part Token), AI Thread Info, Variant, Connections, Property Actions
  - Placement: Create, Duplicate (In Place, To Map, Replicate), Prefabs, Transform (Translate, Rotate, Pull to Camera, Snap to Floor, Scramble, Reset Transform)
  - Selection: Selection (Mass, Collision, Box), Selection Groups
  - Preview: Animation Browser, Model Browser, First Person, Record Camera, AI Visualization
  - Data: Map Extraction, Transfer (Parts, Textures), Port Map
  - Validation: Vanilla Compare, Entity IDs. Game Memory: World Reloader. Viewport: Grid, Resource Monitor (developer), Rendering (these three viewport tools belong to the viewport area)
- **Undo.** One `ViewportActionManager` per view; all loaded maps share it. Edits are `ViewportAction`s (`Execute(isRedo)`, `Undo`), grouped by
  `ViewportCompoundAction`; `DeferredAction` builds a step from what the step before made (move the clones just created). Actions used here:
  EntAdd, EntDelete, EntDuplicate, EntMove, EntRename, EntReorder, EntReplicate, PropChange, PropMultChange, PropArrayCopy, plus tool-specific ones (table below).
  `IMapHistoryItem.Describe()` gives the History text (`MAP_History_*` keys). While any map is loading, `EditLockReason` blocks edits, undo and redo.
- **Dirty state and saving.** An action calls `MapContainer.MarkDirty(MapFileType.X)` (flags MSB, BTL, NVA, Collision, Navmesh, Wall, NVC, Edge, MFR...). Ctrl+S writes
  the dirty files through `MapUniverse` into the project folder. Tools with files of their own are saved in the same Ctrl+S by `MapEditorScreen.Save` (l. 700-711):
  LoadList, EntryFileList, PartsTokenIdList, AiThreadInfo, WorldMap MapInfo; each has its own Save/Revert as well, and counts in the unsaved-changes prompt.
- **Written at once, not by Ctrl+S, and not undoable:** Collision Create/Cleanup/Subtract/Merge/Commit write the hkx binders (Create's part, and the shape swaps, are undoable
  in memory and mark the map dirty), Light Shell, Map Piece Port, Part/Texture Transfer, Asset Variant files, Mass Edit on maps that aren't loaded, Prefab files, Port Map, Break Data.
- **Param rows never bypass the Param Editor.** Port Map and Variant add their rows through its undo stack; they reach regulation.bin when params are saved.
- **Background work.** Snapshot on the main thread, compute on a task, apply on the main thread as one undo step. Used by Query, Auto Assign, navmesh generation,
  first person collision, texture scan/apply, extraction, prefabs, variants, port. In Tauri: commands with progress events and a cancel token.

| Undo action (in `Actions/`) | Owner tool |
|---|---|
| Navigation{Edit,GateEdit,LinkEdit,ModelEdit,NgpEdit,NvmEdit,Stitch,VertexEdit}Action (490 lines) | Navigation |
| CollisionEditorAction (shape swaps + Sekiro wall remaps), FallProtectionAction | Collision Editor |
| EdgeEditAction, WallPaintAction / MfrEditAction | Edges, Walls / Forbidden Regions |
| DisplayGroupEditAction / DuplicateAsVariationAction | Display Groups / Session Preview |
| AssetVariantTintAction, AssetVariantShiftAction (in this scope) | Variant. Scope is the variant's model name, so unloading a map doesn't drop them |

The map core area ports these (`map-actions`, `map-companion-banks`, `map-havok-banks`); the Asset Variant ones belong to maptools-asset-variant.

## 3. Features by tool

### 3.1 Editing actions (`Actions/`, `Common/`)
- **AdjustToGrid**: snap position (X/Y/Z) and rotation to the primary, secondary or tertiary grid, with a "floor" root axis; popup; shortcuts per grid.
- **Delete**: lists references that will break, then removes. **MoveToMap**: refuses name clashes and lights without a target BTL; warns about references left behind.
- **EntityInfo**: Copy Name. **Goto** (Contents), **Frame** (camera), **SelectionOutline** cycles the outline mode. **Reorder**: up, down, top, bottom (parts, regions, events only).
- **EntityRename** (Tools menu, AC6 only): apply the developer's Japanese or English names by index, from `Assets/MSB/<game>/Map Object Names/*.json`, or the project's `.smithbox/Project/Map Object Names`.
- **CreateAction** + `.Targets`: Create New Object (target map, base type, sub type), and the Create entries of every Contents group. The new entry goes at the placement orb.
- **CreateAtPoint**: preset properties, then click a surface to place the marker and click the marker to create; height offset, keep placing, auto name, random rotation, Copy from Selection.
- **MassCreate**: every character, or every asset of a category, as parts in a grid (per row, max rows, spacing), spread over frames. ER/NR assign InstanceID; AC6 differs (l. 570-600).
- **Duplicate**, **DuplicateToMap** (also Copy/Paste), **Replicate** (group, line, circle, square): options for entity ID handling, prefixes, part names, random rotation.
- **Translate** (cycled position increments, discrete mode), **Rotate** (cycled increments, fixed angle, reset), **Scramble** (random offset/rotation/scale ranges, shared scale), **PullToCamera**.
- **SnapToFloor**: ±X/Y/Z, against models, collision or both; offset, max distance, each object separately; live arrows preview. The surface comes from a GPU depth pass (`SnapDepthPass`), and needs a viewport drawn with shadows.
- **AssignCollisionBelow**: ray down on the player collision; writes Part Names [2] and [4] of parts whose Part Names has six entries.
- **PropertiesActionTool**: tabs Display (display group copies), Logic (Assign Collision Below), Game Visibility, plus the Reset Transform tab.

### 3.2 Selection, history, search, mass edit
- **SelectAll**: by type, model name, ceremony (DS3 only), or by commands with AND/OR logic: `name` text (name or alias contains it), `prop:<name>[<i>] <op> <value>` with `=`,`~` (text, ignoring case) and `<`,`>` (numbers); `!` in front inverts.
- **SelectCollisionRef**: referenced collision, or everything referencing the selected one. **BoxSelection**: settings for Alt+drag (hidden in DS2; asset/object wording per game).
- **SelectionGroups**: named groups per map (select and frame, add, pull to camera, duplicate, add/remove members, show/hide, delete group and/or objects), "Follow Renames".
- **History**: lists every step with what it did and which maps; click to undo/redo to it; map filter; count that unloading would drop.
- **Query engine** (`Query/`): enumerates objects and their fields, off the main thread; loaded maps use live objects, others are read from the project. Also used by the FX editor, Nightreign placement, the property view, Map Data and the MCP server, so it's a library, not a tool.
- **Search**: Local (selected or loaded maps) and Global (every map); category, type, name, field, value (Contains, =, <, >, Between), exact, ignore dummies; click loads and selects; Send to Mass Edit; Copy Results.
- **Mass Edit**: Find (scope Selected Objects / map / loaded / All Maps, conditions) then Edit (Set, Add, Subtract, Multiply, Divide, At least, At most, random, Toggle, Prefix, Suffix, Replace) or Delete, with a preview of each change. Loaded maps: one undo step. Unloaded maps: `MsbDirectWriter` rebuilds the MSB and models as a normal save does. An object whose value changed since the preview is counted as stale and skipped.

### 3.3 Display groups (`DisplayGroup*.cs`, 4,298 lines)
View/Selection/Edit tabs over a groups table (Shown, Drawn, Shown By, Draw, Display, Own); views of stored, merged and alternate groups; edit sets: draw+display, display+own, alternate groups and masks, activity, backread, navmesh, connect target.
Presets, View From Collision/Connect, Isolate, Suggest From Nearby (weighted neighbours), and **Auto Assign** (rays from sample points on each collision against the first person collision world; background; one undo). 4 words of groups in DES/DS1/DS2, 8 later.

### 3.4 Visibility, overlays, preview
- **EditorVisibility** (enable, disable, flip; selection or all), **GameVisibility** (dummy/normal conversion; ER "GameEditionDisable" presence), **LowDetail** (finds low detail models by name or by area against triangle count).
- **ViewportFilters**: per-type draw filters, region icons, effect playback distance and count, patrol routes. Items shown differ per game (l. 36-300).
- **RegionIcon** (icons drawn as overlay, clickable), **TileOutline** (m60/m61 boxes with labels, 256/512/1024 m), **MapForbiddenRegion** (MFR boxes), **PatrolDraw** (patrol and walk routes; not DS2), **EnemyAI** (sight, hearing, smell radius from NpcThinkParam; not DES/DS2/DB), **Compass**, **QuickView** (chosen properties in a tooltip), **Ruler** (two points, gizmo, metres).
- **SessionPreview** (NR; shown when a loaded map has parts with a Variation field): hide or ghost what a session wouldn't place, random slot from RandomAppearParam, small bases in place, pattern site labels, Set Variation, Duplicate as Variation, Split by Random Pair.
- **MapEffectPlayback**: SFX/WindSFX/Message regions and asset SFX (`AssetModelSfxParam` row = model number × 1000 + relative ID; `ModelSfxParam` × 10 in DS3/SDT) through the FX display; nearest N only. **MapLightCollector**: BTL lights near the camera, DES Light events + PointLightBank, BB lanterns.
- **MapAnimation**: preview a selected character/asset's animations; hold idle poses on load. **CameraRecord**: record, smooth, play, rename, delete camera clips. **ModelSelector** (Model Browser): switch the selected parts' model (and name, instance ID, params), create a part from a model, list other maps' pieces and port them on double-click.
- **First Person**: pick or drop a spawn, then walk with a capsule on real collision (run, jump, noclip, teleport, slopes, steps, surface name); the collision world is built from game files in the background with edited collision taken from the bank.

### 3.5 Collision Editor (12,568 lines)
Header (show h/l/f, pending edits, Commit, Discard) and tabs: **Edit** (Raise, Lower, Drag, Smooth brush), **Create** (square, triangle, circle, semi-circle, selected FLVERs, user-defined line/plane/box; quadric simplify; materials; h, l and fall protection f; new or overwrite), **Material** (paint, pick, select per face; colour overlay; radius and facing limit), **Subtract** (gizmo box cuts watertight holes), **Merge** (selected parts into the first), **Cleanup** (unused files), plus Help and a glossary.
Rebuilt meshes get new shape keys; in SDT the WALL and NOJUMPWALL marks are remapped to them. `CollisionEditorShapes`, `CollisionEditorMesh`, `CollisionFlverReader` and `CollisionEditorNaming` are also used by the Model Editor's collision tool and the port.

### 3.6 Navigation (29,448 lines), three modes
- **Havok mode** (ER, NR, DB_NT, AC6, DS3, BB, SDT). Overlay (faces by face data, inner/open/connected/user edges, gates, costs, runtime cuts, AC6 flying volume), face inspector, face data painting (set, add, remove bits), Links (user edges, or DS3/BB/SDT "setups"), Stitch (join edges in the map and across NVCs), Edit (vertex brush across linked meshes, Add Face, Remove Face), Gates (move, add, remove, rebuild, costs), Models (placeholder, duplicate, Generate n/o from collision, blockers), Regenerate Map (steps 1-5 in `NavigationRegenerate.cs`), Check (validator; issues the vanilla map also has are marked "inherited").
- **NVM mode** (DES, DS1, DS1R): triangle flags, entities, MCG graph editing, MCP room boxes, vertex/face edits, Models (new MSB navmesh part + NVM + room), Generate, Mark Gates.
- **NGP mode** (DS2, DS2S): flags (level, type, attributes), gates and links, vertex edits, Models, Regenerate, ladder and drop strips, Mark Steep Faces.
Edits never patch derived tables by hand: engines rebuild trees, gates, costs, IDs and connections (`NgpRebuild`, `NvmBoxRule`, `NavigationTree`, `NavigationRemap`).

### 3.7 Other authoring tools
- **Light Shell** (closed, shadow-only map piece from user-defined points, built on a vanilla template piece), **Edges** (SDT EDGE: grapple points, ledges, walls; draw, split, join, checks with fixes), **Walls** (SDT WALL/NOJUMPWALL painting), **Forbidden Regions** (ER .mfr boxes, gizmo, place on surface, fit grid), **Destructibles** (runs the core's BreakDataGenerator).
- **Load Lists**, **Entry File Lists**, **Part Token Lists** (AC6), **AI Thread Info** (AC6; Generate from Maps, slots 5/6/12 handed out in turn).
- **Variant** (`Asset Variant/`): copy an asset or object under a new name with a choice of forked materials and textures, param rows, and parts switched to it; then Tint, Colour Shift (HSV on the source's images, re-encoded in their format) and Collision Material on forked files. The Model Editor shares the panel and the actions.
- **Connections** (ER connect collisions by target map, incoming links by scanning every MSB), **Map Information** (world map with tiles from the game, load maps by tile; ER editor of the mapinfotexbnd layers with brush, fill, pick), **MapListFilter**, **Pinned maps**.
- **Prefabs**, **Part Transfer**, **Texture Transfer**, **Map Piece Port**, **Map Extraction** (OBJ+MTL+PNG/DDS), **Vanilla Compare** (modified/added/removed with Restore), **Entity IDs** (assigned and free IDs of a map), **World Reloader** (live game).
- **Port Map** (`Port/` + `src/.../Port`): a whole map of DS3, NR, DB_NT, SDT, BB or DS1R into ER, or of ER into NR: pieces, materials, textures, collision, objects/assets with physics, params, MSB. No enemies, regions or events. Options: offset, clear target, collision, objects, breakables, light shell.

## 4. Files and formats that must stay compatible

All JSON is written with `ConfigFiles.Write` (UTF-8 without BOM, `<file>.tmp` then rename over). System.Text.Json indented style: two spaces, the platform's newline (CRLF on Windows), and non-ASCII and `<>&'"+` escaped as `\uXXXX`. Match property names and order exactly.

| File | Shape | Code |
|---|---|---|
| `<project>/.smithbox/MSB/Display Groups.json` | `{Presets:[{Name,Groups:[uint]}],LastUsed}` | `DisplayGroupPresetStore` |
| `<project>/.smithbox/MSB/Pinned Maps.json` | `{Maps:[id]}` | `PinnedMapStore` |
| `<project>/.smithbox/MSB/Map List Filters.json` | `{Entries:[{ID:guid,Type:int 0=AND 1=OR,Name,Entries:[..]}]}`; a stub is written if missing | `MapListFilterTool` |
| `<project>/.smithbox/MSB/Map Groups.json` | `{List:{mapId:{MapID,Groups:[{GUID,Name,Objects:[name]}]}}}` | `SelectionGroupsTool`, `MapData` |
| `<project>/.smithbox/MSB/Prefabs/**/*.json` | `AssetContainerBytes` (base64 of an MSB of the game), `PrefabName`, `PrefixSeparator` ("[]"), `Type` (ProjectType number), `TagList`. Get the exact order from a C# fixture | `Prefab/Prefab.cs` |
| `<project>/.smithbox/Project/Asset Variants.json` | `{Variants:[{Variant,Source,Created,Materials,Textures,TextureSources,Shifts:{name:{Hue,Saturation,Value,Suffixes,IsIdentity}}}]}`; case-insensitive keys | `AssetVariantLineage` |
| `<install>/.smithbox/Camera Clips/<ProjectType name>/<name>.json` | not indented; `{Name,Game,MapId,Created,CaptureRate,FovDegrees,Aspect,SmoothedSeconds,Samples:[[t,px,py,pz,qx,qy,qz,qw]]}`; shared with the Cutscene Editor | `Editors/Common/Camera Clips/CameraClip.cs` |
| `<project>/.smithbox/port/<PAIR>.json` | manifest `{AetGroup,AegGroup,AetIds,Matbins,Models,Cleared}`, nulls omitted. Keeps names stable across runs: losing a key renames ported models | `Port/PortConfig.cs` |
| `<project>/.smithbox/port/<PAIR> <src> to <dst> yyyy-MM-dd HH-mm.txt` | the report | `Port/MapPort.cs` |
| `Assets/Game Port/<PAIR>/{Materials,HitMaterials,Layouts}.json` | read only; ship unchanged | `Port/PortConfig.cs`, `PortFlverNr.cs` |

About 310 `CFG.Current.MapEditor.*` / `CFG.Current.Viewport.*` settings are read here; keep the names in `Configuration.json`.

Game files (VFS paths; reads through project over game, writes to the project only):
- **Collision**: `{h|l|f}{map digits}.hkxbhd/.hkxbdt` in the map folder. Files `h10_00_00_00_001234.hkx.dcx`, part `h001234_0000`; DES loose `h0000b0.hkx`; DS1 `h1000B1A10.hkx` (DS1R `.hkx.dcx`); DS2 `h01_0200.hkx.dcx`. Free ID rules in `CollisionEditorNaming.Suggest`.
- **Navigation**: `{map folder}/{map}.nva.dcx`, `{map}.nvmhktbnd.dcx`, `/map/nvc/{name}.nvc.dcx`, AC6 `{map}.nvvhktbnd.dcx`; `/map/{map}/{map}.nvmbnd` + MCP/MCG; DS2 `.ngp`. Map folder is `/map/mAA/mAA_BB_CC_DD` in ER/NR, `/map/mAA_BB_CC_DD` elsewhere. Binder IDs give the set: 10000-19999 n, 20000-29999 o, 40000+1000k quarter k (`NavBinderIds`). NameID rules per game are in `NavigationProfile.cs`.
- **Map pieces**: `mAA_BB_CC_DD_NNNNNN.mapbnd.dcx`; DS1 `mNNNNBxAyy`; DES `mNNNNbx`; the byte-level rename is `MapPieceRename.ReplaceStem` (case kept per match, UTF-16 and single byte).
- **Map textures**: `map/mAA/mAA_0000..0003.tpfbhd` per area (DS1, DS1R, BB, DS3, SDT), `model/map/tAA_BB_CC_DD.tpfbhd` per map (DS2). A copy takes the target's name style and next ID, and goes in the smallest binder.
- **Assets**: `/asset/aeg/aegXXX/aegXXX_YYY{.geombnd,_h.geomhkxbnd,_l.geomhkxbnd}.dcx`; AC6 `/asset/environment/geometry/` with loose `.geomhkx.dcx`; objects `/obj/oNNNNNN.objbnd.dcx` (DS1R 4 digits). Param row = group × 1000 + number. AET `/asset/aet/aetGGG/aetGGG_NNN[_l].tpf.dcx`.
- **AI thread info** `/map/aithreadinfo/{mission:D4}.aith.dcx`; **part tokens** `map/partstokenidlist/partstokenidlist.ptidlbnd.dcx`, one ASCII decimal ID per `\n`-ended line, Enemies then DummyEnemies in MSB order, -1 skipped.
- **Load lists** (`worldloadlistlist`, `ingamestay.loadlist`): Shift-JIS, `#` comments disable a line, null padding to 16 kept; an unchanged file is byte-identical.
- **Entry file lists**: `e{regionEntityID}`, `e{map}999`, `i{map}{index}` (auto invade point). ENFL is already in sb-assets.
- **Map info** `mAA_XX_YY_02.mapinfotexbnd.dcx`: BND4 of two 256×256 24-bit bottom-up BMPs (`tile.bmp`, `tile_01.bmp`). Layers: R Map Piece, G Map Name, B Weather, second file's R Mimicry; 255 = none; rows of `MapPieceTexParam` etc., `_m61` variants in the DLC. Keep each header, replace pixels only.
- **World map**: ER `/menu/71_maptile.tpfbhd/.tpfbdt` + `71_maptile.mtmskbnd.dcx`; NR `/menu/71_maptile_mXX.tpf.dcx` (rules in `WorldMapTileSet.cs`).
- **Extraction**: `<name>.obj`, `<name>.mtl` (UTF-8, no BOM), a texture folder. DES isn't supported.

## 5. Keeping output identical to the C#

- `Dictionary` and `HashSet` list items in insertion order (while nothing is removed); many engines rely on it for face, vertex and gate order. Use `IndexMap`/`IndexSet`, never `HashMap` iteration.
- LINQ `OrderBy` is stable; `List.Sort`/`Array.Sort` aren't. `sb-containers/src/sort.rs` has the .NET introsort.
- `MathF.Round` and `Math.Round` round half to even; C# float expressions are evaluated in f32 left to right. Don't use fused multiply-add or reorder terms.
- `System.Numerics` semantics: row vectors, `Transform(v, m)`, quaternion order (x, y, z, w), `Matrix4x4.Decompose`. Agree on one shared math module.
- `sb-params/src/dotnet.rs` holds .NET number formatting.

## 6. Differences per game

| Topic | Rule |
|---|---|
| Collision Editor | Every game but DB. hkp games (DES, DS1, DS1R, DS2, DS2S) rebuild MOPP shapes; DS3/BB hk2014; SDT hk2016; ER/NR/DB_NT hk2018; AC6 hk2019. Fall protection only in ER, NR, DB_NT (one body per wall run) and AC6 (one compound body) |
| Navigation | n and o sets in ER, NR, DB_NT; n only in AC6 and older. NVC in ER, NR. Gates have 16 cost slots, one per gate in DB_NT and SDT. User edges in ER, NR, DB_NT, AC6; "setups" in DS3, BB, SDT. No face tree in SDT |
| First Person, Auto Assign | All games but DB; the player hit filter is 8, or Map (100) in DS2 |
| Light Shell | A fixed vanilla template per game (`LightShellBuilder.cs` l. 68-75), else one of the map's own pieces. Black texture in area binders for DS1, DS1R, BB, DS3, SDT |
| Map Piece Port | Not DS2. Textures are global in ER, NR, AC6, DB. **Texture Transfer**: DS1, DS1R, BB, DS3, SDT, DS2, DS2S |
| Variant | ER, NR, AC6 assets; DS3, SDT, BB, DS1R objects. No colour shift where the game's textures can't be re-encoded (BB) |
| Prefabs | Not DES, DB, DB_NT |
| ER only | Connections, MFR, map info editor, GameEdition presence. ER+NR: world map, tile outlines |
| NR / SDT / AC6 only | Session Preview / Edges and Walls / part tokens, AI thread info, developer names, flying volumes |
| Vanilla Compare, Entity IDs | Any game / not DS2 |

## 7. Dead code: don't port

- `src/native/NavGen` (all, ~14,200 lines of C++), and the three hk2014 builder files that import it.
- `World Map/WorldMapLayoutTool.cs` (82), `Validation/EntityIdCheckAction.cs` (244): constructed, never shown.
- `Validation/MapValidatorTool.cs` (136; the Save Check replaced it) and `Validation/IrradianceVolumeIdTool.cs` (200): their sections are commented out in `MapToolWindow`. `ViewportRenderingTool` still sets the latter's `FocusRequested`, to no effect. Ask the maintainer before dropping the irradiance fill.
- `Data Transfer/MapDataTransferTool.cs` (101) and `Extraction/*` (725): never drawn in the map editor; import is a TODO. `MapUniverse` and `FlverResource` still fill the insight helper; drop those calls.
- `MapActionHandler.GenerateNavigationData` (MCG/MCP generation) has no caller. Empty `OnShortcut`/`OnContext`/`OnMenu` stubs in many tools.

## 8. C# oddities to report to the maintainers (keep the behaviour unless told otherwise)

- `Prefab.CreateImportAction`: the centre sums parts and regions but divides by all entries, so events pull the placement off centre.
- `PrefabTool.RefreshPrefabList`: `Prefabs.Add` throws when two files hold the same `PrefabName`; one unreadable file stops the whole list.
- `EntityRename` applies names by index, and is wrong on an edited map (the dialog warns).
- `AssetVariantShift.IsIdentity` is a read-only property that is serialised into the JSON; keep writing it.
- A cancelled or failed port leaves the files written before it in the project (the log says so).
