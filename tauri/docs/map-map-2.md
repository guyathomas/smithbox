# Map Editor core and MSB formats: port brief (2 of 2)

Formats, reuse in Rust, coverage and work packages. Behaviour is in `map-map.md`. Format sources are in `src/Andre/SoulsFormats/SoulsFormats/Formats/`.

## 1. MSB: describe it as data, don't port it by hand

**Yes, it can be described as data.** Of the reader statements in the ten live MSB folders, about 95% are a straight property read or an assert, in file order; the writer is the mirror image. About 790 classes (roughly 550 of them entry types) and 57,000 lines come down to a layout table per type plus a small set of hooks.

### 1.1 Shared layout

- File: magic `MSB ` + header (none in DES, DS1), then params in fixed order. A param is `Version, offsetCount, nameOffset, entryOffsets[offsetCount-1], nextParamOffset`, a name such as `PARTS_PARAM_ST`, then the entries. Offsets are 64-bit from DS2 Scholar on, 32-bit before. The last `nextParamOffset` is 0.
- Entry: common head with name offset, type (u32), id, then offsets to data blocks (shape, base, entity, gparam, scene gparam, type data, ...). A block offset of 0 means the block is absent; which types carry a block is a property of the type (`HasTypeData`, `HasGparamConfig`, ... in C#).
- `id` in the file restarts for each type and is recomputed on write; `Event` keeps `OtherID` when it is not -1.
- `Model.InstanceCount` is recomputed from the parts on write.
- Entries are regrouped by type on write: fixed type order per param (`GetEntries()`), original order inside a type.
- `BinaryReaderEx.IgnoreAsserts` (a user setting) turns failed asserts into accepted values. Keep the switch.
- Strings: UTF-16 (Shift-JIS in DES, DS1), written without the ` {n}` suffix, padded per type.
- Trailing padding after an entry differs per type. This is where most byte differences come from, so copy it exactly.

### 1.2 Suggested crate `tauri/crates/sb-msb`

```
src/engine.rs     param framing, block offsets, padding, name disambiguation, index <-> name resolution
src/value.rs      Value, FieldDesc, path parsing ("EntityData.EntityID", "EntityGroupIDs[3]"), get / set
src/shape.rs      Shape enum, Composite children
src/games/<g>/    generated types and layouts (checked in), hooks.rs by hand
```

Each type has two tables:
1. **Properties** in C# declaration order: name, type, array length, default, attributes (`MSBReference`, `MSBParamReference`, `MSBRegionIDReference`, `MSBEntityReference`, `NoRenderGroupInheritence`, `EldenRingAssetMask`, `SupportsAlpha`, `RotationXZY`, `RotationRadians`), whether it has a public setter.
2. **Layout** in file order: `read i32 A`, `assert u8 0`, `pattern 0x20`, `block Gparam`, `if version >= 78 { ... }`, `hook name`.

A Rust macro expands the tables into a plain public struct (field names in snake_case as in the other crates; the C# name stays in `FieldDesc`), `read`, `write` and the by-name API that the property editor and tools need.

Get the tables with a small C# generator placed in `tauri/parity` (it is a build-time aid, not part of the product): reflection gives table 1 in full, Roslyn over the `ReadTypeData` / `Read` / `Write` bodies gives table 2. Any statement it does not recognise must become an explicit `hook` with the C# line quoted, never be dropped. The generated Rust is reviewed and checked in. Compare the read side with the write side and report every asymmetry.

### 1.3 What needs hooks

| Game (folder) | Irregular parts |
|---|---|
| All | header, name <-> index resolution, `CountInstances`, padding rules |
| MSBE (ER) | `PseudoMultiplayer` / `OnlinePseudoMultiplayer` pad 4 not 8; regions above type `RollingObjectOverride` have other block rules; empty layer param |
| MSB_NR | event fields by param version (>= 78, >= 80); entity data in its own struct; `Common_EntityID` |
| MSB_AC6 | `[ThreadStatic] CurrentVersion`: >= 52 changes garage camera events, parts and points. Pass the version as a parameter, not as state |
| MSB_DB_NT | like NR, more types; parts may be AEP prefabs |
| MSBS (SDT) | `SoundSpaceOverride`, `PartsGroupArea`, `AutoDrawGroupPoint`; parts poses param |
| MSB3 (DS3) | layer param, routes, parts poses, bone names; `TypeDataPresence` (Never, Sometimes, Always, AlwaysNull per region type; "Sometimes" keeps whether the file had it) |
| MSBB (BB) | minimum size of string block 0x38 |
| MSB1 (DS1) | string block minimum 0x14, 32-bit offsets |
| MSBD (DES) | big-endian, string block minimum 0x10, `MapstudioTree` (AABB tree over parts), kept from the original file |
| MSB2 (DS2) | `VarintLong`: 32-bit (vanilla) or 64-bit (Scholar), detected from the file; part poses and bone names |

`ShapeType`: Point 0, Circle 1, Sphere 2, Cylinder 3, Rectangle 4, Box 5, Composite 6, None 0xFFFFFFFF. A Composite holds references to child regions by name and index.

### 1.4 Proof

- `Smithbox.Tests/GameData/RoundTripTests.cs` states that `Read(bytes).Write()` is byte-exact for all retail MSBs of ER, NR, AC6, SDT, DS3, DS1R and DS2S. BB, DES and DB_NT have no such test.
- No game files are in the repository. Fixtures must be built in `tauri/parity` from C#: for every type of every game, one entry with each property set to a distinct non-default value (by reflection), plus default entries, blank and duplicate names, references, every shape, every version branch. Compare Rust output byte for byte, and compare a JSON dump by C# property names.
- When run on the user's machine with game data, a round trip over all maps is the final check: provide it as an ignored test that reads paths from `game_data.txt`.

## 2. Companion formats

Already done: BTL, BTAB, ENFL (`sb-assets`). All others get plain structs in the style of `sb-assets`. Proposed home: new crate `sb-mapfiles`, one module per format, so agents don't collide.

| Format | Lines | Notes |
|---|---|---|
| NVA (and NVVA) | 1,840 | magic NVMA or NVVA by version; versions for DS3 / BB / SDT, ER, NR, AC6, Duskbloods, AC6 nav volumes; section 12 optional (`HasSection12`), each section has its own version; `Unk` size by version; rotation is radians |
| BTPB | 415 | DS2LE, DS2BE, BB, DS3 variants; endianness byte at 0x10; group size 0x40 / 0x48 / 0x98, probe size 0x1C / 0x48 |
| GRASS | 305 | fixed struct sizes 0x14 / 0x24 / 0x18 / 0x18; a bounding box tree |
| FVB | 455 | version 1 (entry 0x60) and 2 (0x70) |
| IVINFO | 102 | irradiance volume info; ID and bake number come from the file name |
| ACB | 682 | DS2 asset configuration; endianness guessed from an offset larger than the file; offset table rebuilt on write |
| NVC | 264 | magic NVMC, versions 1-3 |
| NVM | 427 | DS1 / DES navmesh; endian from the first int; box tree |
| MCP, MCG | 179 + 338 | endian from the first int (2 and 1); DES big-endian |
| NGP | 721 | magic NVG2, vanilla 32-bit, Scholar 64-bit |
| AIP 134, MPW 133, MSLD 331, MFR 300 | 898 | ER invasion points, ER multiplayer walls (fixed panel size), AC6 mission limits, ER forbidden regions |
| WALL 366, NOJUMPWALL 71, EDGE 189 | 626 | SDT; WALL has an optional tree |
| AITH 229 | 229 | AC6 thread info, `/map/aithreadinfo` (tool) |
| BREAKOBJ, BREAKOBJ2, BREAKGEOM, BreakPieces | 520 | destructible data (tool, `src/Smithbox.Program/Formats/BreakData*`) |
| CLM2 176, HKXPWV 452 | 628 | used by the Model Editor only; listed here so that no format is lost |

## 3. Banks (`Data/`)

| Bank | Lines | Games | Notes |
|---|---|---|---|
| MapBank, MapContainer, MapData | 1,810 | all | session, JSON files, metadata |
| AssetConfigurationBank | 199 | DS2, DS2S | ACB |
| AutoInvadeBank 178, MultiPlayerWallBank 128, MfrBank 180, NavigationBank 286 | 772 | ER (Navigation also NR, DB_NT, AC6) | |
| MapLimitBank | 137 | AC6 | MSLD areas and edges |
| LightAtlasBank 298, LightProbeBank 313 | 611 | DS3, BB, DS2, DS2S | loose or in gibhd |
| FogVolumeBank | 416 | AC6, ER, NR | file half and GPU settings half |
| NvmBank 316, NgpBank 164 | 480 | DES, DS1, DS1R; DS2, DS2S | documents swapped whole |
| WallBank 1,033, EdgeBank 868 | 1,901 | SDT | file half and display half |
| HavokCollisionBank 1,169, HavokNavmeshBank 628 | 1,797 | see part 1, 3.1 | editable documents, add / remove binder entries, dirty names |
| PrefabAssetBank | 121 | DB_NT, DB | `AEP*` models hold a small MSB (`/asset/aep/mapstudio`) shown at the part |
| GrassBank | 340 | ER, NR, DB_NT, DB, SDT, AC6 | builds grass instances around map pieces and assets |
| GparamLightingBank | 1,151 | BB, DS3, SDT, ER, NR, AC6 | map -> GPARAM file choice, light sets, weather overlays, time of day |
| DrawParamLightingBank | 680 | DES | `mAA_*` draw params; per-part light sets |
| DolLightmapBank | 472 | DS3, BB | baked lightmap atlas per part |
| IrradianceVolumeBank | 862 | AC6, ER, NR | bakes, volume table |
| LightProbeGridBank | 322 | games with `GparamProfile.HasLightProbes` | probe table for the GPU |

Loaded data belongs to a view, except grass, which all views share. Unloading a map calls `OnUnloadMap` on each bank and unsaved bank edits are dropped with it.

## 4. Dead code: no port

- MSBFA, MSBV, MSBVD, MSBN (22,300 lines): nothing outside `Formats/MSB` uses them and no project type exists for those games.
- NVVE, ONAV, PMDCL, FMB format classes: no users in the program.
- `Framework/MapStudioTree.cs` (234), `NavigationContext.cs` (26), `NavigationRegion.cs` (62), `Connections/MapConnections_AC6.cs` (9, empty).
- `src/Andre/Andre.Formats/GameRead/MsbGameReader.cs` is live, but belongs to the virtual file system area (`GameReadGuard` checks what the game would read).
- Enums without users: `EntityFilterType`, `MapDuplicateToMapType`, `MapEditorContext`, `MapValidationType`. JSON types without users: `EntitySelectionGroup*`.
- XML serialization in `MapContainer` / `Entity` (`SerializeToXML`, `XmlIgnore`), `CollectGarbage`, `MapActionHandler.GenerateNavigationData`.
- Meta attributes MapRef, SpecialHandling.

## 5. Coverage: file to package

Files not named individually are covered by the folder line. "Split" means that the data half and the display half go to different packages; port the named half only.

| Files | Package |
|---|---|
| `Formats/MSB/*.cs` (shared), `MSBE/` | map-msb-core |
| `MSB-NR/` / `MSB-DB-NT/` / `MSB-AC6/` / `MSB2/` | map-msb-nr / -dbnt / -ac6 / -ds2 |
| `MSBS/`, `MSB3/` | map-msb-sdt-ds3 |
| `MSBB/`, `MSBD/`, `MSB1/` | map-msb-bb-des-ds1 |
| NVA, NVC, NVM, MCP, MCG, NGP | map-fmt-nav |
| BTPB, GRASS, FVB, IVINFO, ACB | map-fmt-light |
| AIP, MPW, MSLD, MFR, WALL, NOJUMPWALL, EDGE, AITH, BREAK*, BreakPieces, CLM2, HKXPWV | map-fmt-misc |
| `Data/MapData.cs`, `Framework/META/*`, `MapPropertyCache.cs`, `JSON/*`, `Enums/*`, `Smithbox.Data/Assets/MSB` | map-meta |
| `MapUniverse.cs` (without DS2 generator methods), `Data/MapBank.cs`, `MapContainer.cs`, `Framework/MsbGameAdapter.cs`, `MapPlacement.cs`, `MapTransformNode.cs`, `MapSelection.cs`, `Utils/MsbUtils.cs`, `MapEditorUtils.cs`, `SavingFailedException.cs`, data half of `Common/Entity/Entity.cs`, `MsbEntity.cs`, `EntityHelper.cs`, all of `Common/Universe/*`, `Common/Utils/PropFinderUtil.cs`, `MsbEntityIds.cs` | map-session |
| `Framework/MergedParamRow.cs`, `MapUniverse.cs` 1196-1400 and 1458-1565 | map-ds2-generators |
| `Framework/Connections/*`, `ConnectCollisions.cs`, `Nr*.cs` | map-placement-rules |
| `Actions/DeferredAction.cs`, `Actions/Map Objects/Ent*.cs`, `DuplicateAsVariation`, `LightAtlasEntryAdd`, `Actions/Properties/*` (without `MapHavok*`), `MsbNaming`, `MsbReferences`, `MapHistory`, `LightAtlasResolver`, `LightAtlasEntryCreator`, `Utils/MapEditorActionHelper.cs`, `MapActionHandler.cs` | map-actions |
| `MapCheck.cs`, `MsbDiff.cs`, `MapVanillaCompare.cs`, `MapContentTreeSearch.cs` | map-check-search |
| `Data/`: AssetConfiguration, AutoInvade, MapLimit, Mfr, MultiPlayerWall, LightAtlas, LightProbe, Navigation, Ngp, Nvm, PrefabAsset banks; file half of FogVolume, Wall, Edge banks; actions `Navigation*`, `MfrEdit`, `EdgeEdit`, `WallPaint` | map-companion-banks |
| `HavokCollisionBank`, `HavokNavmeshBank`, `HavokCollisionMeshBuilder`, actions `CollisionEditor`, `FallProtection`, `MapHavok*ListEntry` | map-havok-banks |
| Display half of `Entity.cs`, `MsbEntity.cs`; `DrawableHelper`, `PlacementEntity`, `MapResourceHandler`, `GrassBank`, `GrassPlacement`; display half of Wall and Edge banks; `BasicFilters`, `RegionFilters` | map-scene |
| `GparamLightingBank`, `DrawParamLightingBank`, `IrradianceVolumeBank`, `LightProbeGridBank`, `DolLightmapBank`, display half of `FogVolumeBank` | map-lighting |
| `MapEditorScreen.cs`, `MapEditorView`, `MapViewportView`, `MapToolWindow`, `MapViewHandler`, `MapViewportHandler`, `MapShortcuts`, `MapCommandQueue` | map-shell-ui |
| `MapListView`, `MapTargetPicker`, `MapSaveCheckWindow` | map-list-ui |
| `MapContentView`, `MapEntityTypeCache` | map-content-ui |
| `GUI/Properties/*`, `Framework/Decorators/*` | map-properties-ui |
| `GUI/Map Data/*` | map-data-ui |

`Common/Entity/ModelEntity.cs`, `TimeActModelEntity.cs`, `CharacterComposition.cs`, `FaceComposition.cs`, `ModelFileChoices.cs` belong to the Model and animation areas; `AliasHelper`, `SearchFilters`, `FilePathUtils`, `EditorFilters`, `UndoStack` to the shell area; `Editors/Viewport/**` and `Renderer/**` to the renderer area.

## 6. Work packages

Contents, notes and checks of each package are here. Where dependencies, order or crates differ, `packages.tsv` and
`architecture.md` §14 are right.

Order: the MSB core first (it fixes the field API that everything uses), then other games and formats in parallel, then the session, then the rest in parallel. UI packages can start on the JSON API of `map-session` as soon as its command types are written.

| Id | Lines | Layer | Depends on | Difficulty | Priority |
|---|---|---|---|---|---|
| map-msb-core | 9,600 | format | sb-io, sb-containers | hard | core |
| map-msb-nr | 8,300 | format | map-msb-core | medium | core |
| map-msb-ac6 | 7,500 | format | map-msb-core | medium | core |
| map-msb-sdt-ds3 | 10,300 | format | map-msb-core | medium | core |
| map-msb-bb-des-ds1 | 9,600 | format | map-msb-core | medium | common |
| map-msb-ds2 | 3,050 | format | map-msb-core | medium | common |
| map-msb-dbnt | 9,600 | format | map-msb-core, map-msb-nr | medium | niche |
| map-fmt-nav | 3,770 | format | sb-io, sb-containers | medium | common |
| map-fmt-light | 1,960 | format | sb-io, sb-containers | easy | common |
| map-fmt-misc | 2,900 | format | sb-io, sb-containers | easy | niche |
| map-meta | 1,900 | backend | map-msb-core | easy | core |
| map-session | 7,000 | backend | all live MSB packages it opens (start with map-msb-core), map-meta, sb-assets | hard | core |
| map-ds2-generators | 500 | backend | map-session, map-msb-ds2, sb-params | medium | common |
| map-placement-rules | 1,900 | backend | map-session, map-msb-nr, sb-params | medium | common |
| map-actions | 5,000 | backend | map-session | hard | core |
| map-check-search | 1,930 | backend | map-session, map-placement-rules, map-actions | medium | core |
| map-companion-banks | 4,000 | backend | map-session, map-fmt-nav, map-fmt-light, map-fmt-misc | medium | common |
| map-havok-banks | 2,250 | backend | map-session, sb-havok | hard | common |
| map-scene | 6,000 | renderer | map-session, map-companion-banks, map-havok-banks, renderer | hard | core |
| map-lighting | 3,750 | renderer | map-scene, sb-scripts (GPARAM), map-fmt-light | hard | common |
| map-shell-ui | 3,300 | full-stack | map-session, map-actions | medium | core |
| map-list-ui | 1,560 | ui | map-shell-ui, map-check-search | medium | core |
| map-content-ui | 1,860 | ui | map-shell-ui, map-check-search | medium | core |
| map-properties-ui | 5,000 | full-stack | map-shell-ui, map-actions, map-meta, map-check-search | hard | core |
| map-data-ui | 3,430 | ui | map-shell-ui, map-check-search, map-actions | medium | common |

### 6.1 Notes per package

- **map-msb-core**: do the C# generator, the engine, shapes and MSBE end to end, then freeze the macro and `FieldDesc` API and write a short guide in the crate for the packages after it. The game packages then only run the generator, write hooks and fixtures. Each adds only its own folder and one line in `lib.rs`.
- **map-session**: publish a facade enum `Msb` over the games with common accessors (name, model, transform, entity ID, groups, lists of parts, regions, events). A game not ported yet returns "not supported" rather than blocking the package. Test with C# fixtures: `MsbGameAdapter` output for a small map per game, including added models; save order; dirty flags; unload scopes.
- **map-ds2-generators** needs layouts from the six param definitions; test the join, the split on save and the duplicate ID failure.
- **map-actions**: unit test every action as execute, undo, redo with a full comparison of the map, plus C# fixtures for `MakeUnique`, unique IDs and the replicate positions.
- **map-scene**: it consumes the renderer's scene API. The visibility rules (draw groups, display groups, `NoRenderGroupInheritence`, filters, editor visibility) are data logic and should be unit tested without a GPU.
- **map-lighting**: `ResolveCached` output (all lighting numbers for a GPARAM, light set, hour) can be compared with the C# as JSON.
- **map-properties-ui**: commit rules from `CLAUDE.md`: a text field applies when it is left, not on Escape; dialogs with several inputs apply only by their button.
- **map-shell-ui** opens tool panels by id; the tools area registers its panels there.
