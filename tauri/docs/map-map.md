# Map Editor core and MSB formats: port brief (1 of 2)

Read this file for behaviour. `map-map-2.md` holds the MSB and companion format design, the per-file coverage table, dead code, and the work packages.

Paths below are relative to `src/Smithbox.Program/Editors/Map Editor/` unless they start with `src/`.
Tools (`Tools/**`, about 90k lines) belong to another survey; this area only provides what they build on.
`BTL`, `BTAB` and `ENFL` are already ported in `tauri/crates/sb-assets`.

## 1. Size and shape

| Part | C# lines | Nature |
|---|---|---|
| MSB formats in use (10 games) | ~57,000 | Very regular; about 95% of reader statements are a straight `X = br.ReadT()` or an assert. Generate it. |
| MSB formats with no user (MSBFA, MSBV, MSBVD, MSBN) | ~22,300 | Dead. Do not port. |
| Companion formats (section 2 of part 2) | ~8,900 | Small, hand port |
| `Data/` | ~12,000 | Map session, file banks, lighting banks |
| `Framework/` | ~11,500 | Selection, search, checks, naming, decorators, NR placement |
| `GUI/` | ~11,000 | Views |
| `Actions/`, `Utils/`, `Enums/`, `JSON/` | ~6,000 | |
| `MapEditorScreen.cs`, `MapUniverse.cs` | 2,585 | Editor shell; load, unload, save |
| `Editors/Common/Entity`, `Common/Universe`, `Common/Utils` (shared) | ~8,400 | `Entity`, `MsbEntity`: half data logic, half drawables. Also used by the Model Editor |

## 2. Data model

```
MapEditorScreen (one per project)
  MapViewHandler -> MapEditorView (1..n, each with its own universe, selection, undo stack, viewport)
    MapUniverse  -> load queue, load / unload / save
    MapBank      -> Maps: mapID -> MapWrapper { MapContainer or null }
      MapContainer : ObjectContainer (Data/MapContainer.cs)
        Objects        flat List<Entity>; ORDER = order written to the MSB
        RootObject     Entity tree (MapRoot -> MapOffsetNode, light parents, generators, navmesh)
        Models, LoadedModels, per-file dirty flags, MsbVersion counter, SaveError
          MsbEntity : Entity { WrappedObject = the format object, Type = MsbEntityType, drawables }
```

- `WrappedObject` is the real format object (`MSBE.Part.Enemy`, `BTL.Light`, `NVA.Navmesh`, `Param.Row`, ...). The editor has no second model, so the property editor, search, diff and mass edit all work by reflection on it.
- `MapContainer.Objects` order for one map: parts, regions, events, then part poses (DS2, DS3). Light, probe, navmesh and other companion entities are also in `Objects`, but go to their own file. When the MSB is built, entities are put into their typed list in `Objects` order, and `GetEntries()` concatenates the typed lists in a fixed order per game.
- `MsbEntityType` (`Enums/MsbEntityType.cs`): MapRoot, Editor, Part, Region, Event, Models, Routes, Layers, Light, PartPose, DS2Generator, DS2GeneratorRegist, DS2Event, DS2EventLocation, DS2ObjectInstance, AutoInvadePoint, LightAtlas, LightProbeVolume, Navmesh, AssetConfiguration, MultiPlayerWall, MapLimitArea, MapLimitEdge, FogVolume. The names appear in links and in saved settings.
- `MapFileType` (`Enums/MapFileType.cs`, flags): MSB, BTL, AIP, BTAB, BTPB, ACB, NVA, Collision, Navmesh, Wall, MPW, NVVA, MSLD, FVB, NVC, Edge, MFR. `MapContainer.GetFileType(MsbEntityType)` maps an entity to the file an edit makes dirty. `MarkEntityDirty` sets the flag and records the map in the undo action's scope.
- `MapTransformNode` is the wrapped object of `MapOffsetNode`. The map offset comes from the MSB's map offset event: DS2 (translation), BB, DS3, SDT (position and Y rotation), AC6 (translation and rotation). ER and NR open-world tiles get a root transform from `MapConnections_ER/NR.GetMapTransform` instead. The root transform is display-only: positions in files stay local to the map.

**Rust shape to use.** An arena of entities with stable ids: `EntityId -> { map, kind, payload: enum, parent, children }`. Payloads are the ported format structs. The UI never holds an object: it holds entity ids, which are unique in the whole project (architecture.md §4.6), and property paths. DS2 generators are the exception to the payloads: they hold ids of param rows (§5.4). A change of type replaces the payload under the same id. Undo actions store ids and values, never references to objects.

### 2.1 Transforms (`Common/Entity/Entity.cs` 1518-1684, `MsbEntity.cs` 1661)

- `Position`, else `PositionX/Y/Z`. `Rotation` is Euler degrees applied X, then Z, then Y (quaternion `qy * qz * qx`, `Renderer/Scene/Transform.cs` 56), unless the property carries `[RotationRadians]` (only BTL, FVB, MPW and NVA have it). No property carries `[RotationXZY]`, so that branch is dead.
- `RotationX/Y/Z` floats (DS2 param rows): Y gets +180 degrees. Only `RotationY` present (AIP): Y rotation, no +180.
- No rotation but `Forward` / `Upward` vectors: a look rotation. FLVER nodes and dummies have their own branch (Model Editor).
- `Scale` as stored. Regions take scale from the shape: Box W,H,D; Sphere r; Cylinder r,h,r; Rectangle W,0,D; Circle r,0,r. DS2 event locations use `ScaleX/Y/Z`. MPW uses fixed panel size. MSLD edges come from their two ends. A zero scale is replaced by 0.1 so it still draws.
- A gizmo edit goes back through `GetUpdateTransformAction`, which writes the same fields (and undoes the +180, converts to degrees or radians).

### 2.2 Names and references

- MSB files reference by index, the editor by name. On read every duplicate or blank name gets a ` {n}` suffix so it is unique within its list; on write ` \{\d+\}` is stripped. References are the string properties marked `[MSBReference(ReferenceType = ...)]` (182 of them), `[MSBRegionIDReference]` (int, by `RegionID`), and `[MSBParamReference]` (25, to a param row).
- `MsbReferences.GetSlots(entity)` lists reference fields (top-level properties and their array elements). The list looked in is parts, regions or events, not the exact subtype (`MsbNaming.CanReferTo`): a DS1 object's `CollisionName` may name a map piece.
- Lookup on write: null or empty gives -1; exact match, then case-insensitive; otherwise `MissingReferenceException` with the message `"{referrer}" references "{name}", which does not exist`. The save dialog depends on it carrying the referrer and the name.
- `Entity.BuildReferenceMaps` builds references and reverse references for the whole map; it is rebuilt after add, delete, rename, type change.
- `MsbNaming.MakeUnique`: a trailing `_digits` (up to 9 digits) counts up keeping its width; otherwise `_0001` is appended. `alwaysNew` skips the case where the name is free.
- Entity IDs (`Common/Utils/MsbEntityIds.cs`) are at one of `EntityID`, `Common_EntityID` (NR, DB_NT regions), `EntityData.EntityID` (NR, DB_NT parts); int in older games, uint in ER, NR, AC6, DB_NT.
- Unique ID ranges (`Utils/MapEditorActionHelper.cs`): AC6 100..9999; ER, NR `{AA}{BB}0000..9999`, m60 `10{BB}{CC}0000..9999`, m61 `20{BB}{CC}...`; other games `{AA}{second digit of BB}0000..9999`, DS1 preferring 10000 and up; upper limit exclusive. DS2 and lights have none. Search upward from the source ID first, then from the start; 0 when full. An object without an ID keeps none.

## 3. Loading (`MapUniverse.LoadMapAsync`)

1. Maps load one at a time from a queue; "Load Related Maps" (ER) may load concurrently. Loading must stop cleanly when the project closes or reloads.
2. Havok collision and navmesh binders start loading unless `MapEditor_SkipHavokLoad`.
3. Read order: MSB, model and texture load lists, BTL, AIP, MPW, FVB, irradiance, MSLD, BTAB, BTPB, ACB, NVA, NVVA, open-world tile transform, DS2 generator params. Then the map is published, models and textures load, render models update, reference maps are built, duplicate region entity IDs are logged.
4. Reads come from the merged file system: project file, else game file. A companion file that fails to read logs an error and the map still loads.
5. DS2 maps refuse to load unless the Param Editor is available. Duskbloods (`DB`) MSBs have no adapter and cannot be opened; only the network test (`DB_NT`) can.

### 3.1 Files per map

Files are found by the project file locator (`Project Editor/ProjectFileLocator.cs`, other area) by extension, in `/map/**` or `/asset/aep/mapstudio`; `autoroute` folders and low-detail archives are excluded.

| Kind | Location | Games |
|---|---|---|
| MSB | `*.msb[.dcx]` | all |
| BTL lights | `*.btl[.dcx]`; file name contains the map ID. DS2: `light.btl.dcx` in `/model/map/*.gibhd` + `.gibdt` | BB, DS3, SDT, ER, NR, AC6, DS2, DS2S |
| BTAB | `*.btab.dcx`; DS2: entry ending `atlasinfo.btab.dcx` in the gibhd | DS3, BB, DS2, DS2S |
| BTPB | `*.btpb.dcx`; DS2: entry ending `pointcloud.btpb.dcx` | DS3, BB, DS2, DS2S |
| ACB | entry `*.acb` in the map piece binder `/model/map/*.mapbhd` + `.mapbdt` | DS2, DS2S |
| AIP | `/other/*.aipbnd.dcx` | ER |
| MPW | `*.mpw` (m60, m61) | ER |
| MFR | `/map/{mAA}/{mapID}/{mapID}.mfr.dcx` | ER |
| FVB, IVINFO (`*.ivinfobnd`, entry `_GIIV{id:4}_{bake:2}.ivinfo`), `*_envmap_*` textures | `/map` | ER, NR, AC6 |
| MSLD, NVVA | `/map` | AC6 |
| NVA + `*.nvmhktbnd` | `/map` | DS3, BB, SDT, ER, NR, AC6, DB_NT |
| NVC | `/map/nvc/` | read ER, NR, DB_NT, AC6; saved for ER |
| NVM binder `/map/{id}/{id}.nvmbnd[.dcx]`, MCP, MCG | `Tools/Navigation/NavigationNvm.cs` profile; a `.dcx` path falls back to the bare one | DES, DS1, DS1R |
| NGP | `/map/{id}/{id}.ngp` | DS2, DS2S |
| Collision | `*.hkxbhd/bdt`; loose `*.hkx`; DS2 `/model/map/*.hkxbhd` | by `GameProfile.MapCollision` |
| WALL, NOJUMPWALL | `map/{id}/{id}.wallbhd` + `.wallbdt`, entries `.wall.dcx`, `.nojumpwall.dcx` | SDT |
| EDGE | `map/{id}/{id}.edgebhd` + `.edgebdt`, entries `.edge.dcx` | SDT |
| DOL lightmaps | `/map/{mAA}/gi_env_{mAA}.tpfbhd` + `.tpfbdt` | DS3, BB |

DS2 generators are params named `generatorregistparam_`, `generatorlocation_`, `generatorparam_`, `eventparam_`, `eventlocation_`, `mapobjectinstanceparam_` + mapID. All six must load or `DS2GeneratorsLoaded` stays false and nothing is written. `MergedParamRow` joins the location and generator rows with one ID into one object; new rows get default names `regist_`, `generator_`, `event_`, `eventloc_`, `objinstance_` + ID.

## 4. Saving (`MapUniverse.SaveMap`, line 982)

- Only files whose dirty flag is set are written, unless "Allow Unmodified Save" is on. A flag is cleared only if no edit came in after serialization (`MsbVersion`).
- Order: BTL, AIP, MPW, FVB, MSLD, BTAB, BTPB, ACB, NVA, NVVA, collision and navmesh (ER, AC6, NR, DB_NT, DB), NVC and MFR (ER), collision (other games), navmesh binder (DS3, SDT, BB), NVM set (DES, DS1, DS1R), NGP (DS2, DS2S), WALL and EDGE (SDT), then the MSB. The BTL is only written if its lights differ from the file (compared as JSON).
- Writes go to the project folder with the game's relative path. Binder pairs are written together (`ProjectFS.WritePair`).
- MSB: `MsbGameAdapter` reads the original file again, carries over what the editor does not hold, fills entries from `Objects`, serializes on the UI thread, then compresses and writes in the background (`SaveJob`, `BackgroundSave`).
- DS2 params are written after the MSB, uncompressed, through a temp file with `.bak` / `.prev` copies. Duplicate IDs in a param make the save fail.
- After writing: cutscene cast cache forgotten, duplicate region IDs logged, prefab bank invalidated for that map.
- Save is refused while the map is still loading. Any failure becomes a `SavingFailedException` that also lands in `MapContainer.SaveError` (shown in the Map List).
- A missing reference opens a dialog: Yes clears the reference (undoable `ClearReferencesAction`), No selects and frames the object, Cancel. Autosave and crash recovery never open dialogs.
- Save All also saves per-view load lists, entry file lists, parts token ID lists, AI thread infos and the MapInfo bank.

### 4.1 What the MSB save carries over (`Framework/MsbGameAdapter.cs`)

| Game | Class | From original | Compression | SibPath root |
|---|---|---|---|---|
| DES | MSBD | Trees | none | `N:\DemonsSoul\data\Model\...` |
| DS1, DS1R | MSB1 | - | none | `N:\FRPG\...` |
| DS2, DS2S | MSB2 | - | none | none |
| BB | MSBB | - | DFLT_10000_44_9 | `N:\SPRJ\...` |
| DS3 | MSB3 | Layers, Routes | DFLT_10000_44_9 | `N:\FDP\...` |
| SDT | MSBS | PartsPoses, Layers, Routes | DFLT_10000_44_9 | `N:\FDP\...` |
| ER | MSBE | Layers, Routes | DFLT_10000_44_9 | `N:\GR\data\...` |
| NR | MSB_NR | Layers, Routes | DFLT_11000_44_9_15 | `W:\CL\data\...` |
| AC6 | MSB_AC6 | Layers, Routes, param versions | KRAK_MAX | `N:\FNR\data\...` |
| DB_NT | MSB_DB_NT | Layers, Routes | DFLT_11000_44_9_15 | `W:\PHX\data\...` |

Model list: models from the file are kept as they are; a model is added for each part `ModelName` that has none, its type chosen by the name's prefix (ignoring case), its path by the template of that type. Copy the templates from the file exactly: BB map-local names add `A{area}`, objects use `{name[0..3]}\{name}`, ER assets `Asset\Environment\geometry\{name[0..6]}\{name}\sib\{name}.sib`. A name that matches no prefix is skipped.

Two hazards:
- New models are ordered with `OrderBy(q => q.Key)`, .NET's culture-sensitive string order. Names are ASCII letters, digits and `_`, so implement an ICU-root-like compare for that set (punctuation before digits before letters, case only as a tie-break, lower case first) and check it with a C# fixture.
- Param `Version` values are only carried for AC6. Other games write the constructor defaults. NR event fields are read depending on the version (>= 78, >= 80), so test a file of each version.

### 4.2 Save Check (`Framework/MapCheck.cs`, `GUI/MapSaveCheckWindow.cs`)

Runs before a manual save when "Check Maps Before Saving" is on, and from Check Maps Now and the Map Validator tool. Errors stop the save; warnings too if "Stop on Warnings". The window is not modal, lists issues (click selects the object), offers Save Anyway. Not run for autosave or exit.

| Kind | Severity | Rule |
|---|---|---|
| BrokenReference | error | a reference slot names no object of its list |
| DS2DuplicateID | error | same ID twice in one DS2 param |
| DuplicateName | warning | same name in a list and something refers to it |
| DuplicateEntityID | warning | ID > 0 used twice |
| MissingParamRow | warning | `ThinkParamID`, `NPCParamID`, `CharaInitID`, `ChameleonParamID` name no row (-1 ignored); needs params loaded |
| ConnectCollision (ER) | error over 16 distinct target maps or over 4 foreign areas; else warning | missing target map, no collision file, no collision, model mismatch, bad load level / world state, never active |
| SessionPlacement (NR) | warning | `VariationAlsoPlus10` ignored, partial scenario key triple, variation in a fixed block, random-appear row missing or without slots |

Sort: severity, map ID (ordinal), kind, object order.

## 5. Edits and undo

- One `UndoStack` per view, wrapped by `ViewportActionManager` (`Editors/Viewport/Action`, viewport area). Each action has `Execute(isRedo)`, `Undo()`, a set of touched map names, and optionally `IMapHistoryItem.Describe()` for the History window (`Framework/MapHistory.cs`). `ActionEvent.ObjectAddedRemoved` tells the scene and lists to refresh.
- Unloading a map drops the history steps that touched it, and only those. The unload dialog says how many.
- A drag is one step. A gizmo drag moves temporary transforms and commits once on release (`GizmoTargets.cs`); a slider undoes and replaces its own last uncommitted action, which in Rust is `project.live` (architecture.md §5.1).
- Redo restores the very objects made on the first execute (same IDs, same random rotation). Do the same with stored payloads.

| Action (`Actions/**`) | Behaviour to keep |
|---|---|
| PropChange, PropMultChange | path with array and struct indices; a `Name` change runs LightAtlasResolver; a `ModelName` change also edits BTAB entries (`LightAtlasEdit`) and reloads the render model |
| PropPosition / Rotation / Scale, PropArrayCopy | paste of the copied value |
| Add/RemoveListEntry | `List<T>` properties |
| DisplayGroupEdit | uint arrays of draw / display / mask groups |
| EntAdd | from Create and from paste; parent chosen by `MapPlacement.GetDefaultParent` |
| EntDuplicate | clone inserted right after the source, or after the last object of its type (other map, or "place at list end"); new unique name always; optional unique entity ID, unique instance ID, self part names (ER `PartNames`, `UnkT54PartName`), cleared entity / group IDs, random rotation, a new Map Group; selection moves to the clones |
| EntReplicate | Group, Line, Circle, Square patterns (`Tools/Common/ReplicateAction.cs` has the enums and the dialog); DS2 generators get new param rows |
| EntDelete | keeps index and parent for undo; BTAB entries of deleted parts removed if the setting is on |
| EntRename | optional rewrite of every reference to it; the community name and Map Group entry move with it |
| EntReorder | Up, Down, Top, Bottom; the selection moves as a block |
| EntMove, DuplicateAsVariation, DeferredAction | move to another map; copy, then a follow-up action that is built once and replayed |
| EntChangeType | new object of the target type; copies every property that exists under the same name (including private setters), copies arrays; used for Enemy <-> DummyEnemy, Object <-> DummyObject / Asset |
| LightAtlasEntryAdd, `LightAtlasResolver`, `LightAtlasEntryCreator` | keep BTAB in step with parts (automatic add, delete, adjust settings) |
| CollisionEditor, FallProtection, MapHavokAdd/RemoveListEntry | edits on Havok documents (`sb-havok`) |
| Navigation*, MfrEdit, EdgeEdit, WallPaint | swap a whole document in a bank; used by tools |

Cloning (`Entity.DeepCopyObject`, `IMsb*.DeepCopy`) is a plain `Clone` in Rust.

## 6. The entity property editor and reflection

`GUI/Properties/MapMsbPropertyView.cs` + `MapPropertyCache.cs` + `Framework/META` + `Framework/Decorators`.

1. `MapPropertyCache` lists the public instance, non-indexer properties of a type sorted by `MetadataToken`, that is, in the order they are declared.
2. `PropEditorGeneric` walks them:
   - array: a tree with one row per element; `List<T>`: a tree with add and remove, 100 per page
   - `MSB.Shape`: a combo of Point, Sphere, Cylinder, Box, Composite, Rectangle, Circle (picking one makes a new shape with default sizes; one object at a time)
   - `BTL.LightType`: combo Spot, Directional, Point
   - other class: a nested tree; otherwise a value row
3. Skipped: properties without a setter (unless arrays), `Name` of an entry (edited in the Summary), meta `Hidden` or `IndexProperty`, names starting `unk` when "Display Unknown Properties" is off, and rows the filter hides. The filter matches name or AltName, `val:` matches values, with an Exact toggle.
4. Widgets: int, short, sbyte number inputs; uint, ushort, byte, long, string text inputs (commit when the field is left, not on Escape); `IsBool` meta gives a checkbox writing 1 or 0; bool; float drag, step 0.1; Vector2, Vector3 (scale is disabled for enemies); enum combo; `Color` with alpha if `[SupportsAlpha]`.
5. Several objects: shown if all have the same type, values of the first, edits applied to all (`PropMultChangeAction`). DS2 param rows cannot be edited together. Mixed types show the Summary only.

Rows added under a field, in this order (`MapEditorDecorations.cs`): model name link, param reference, talk ESD reference, FMG reference, MSB reference (frame, select, display text), region ID reference, project enum, meta enum, alias enum (particle, sound, flag, talk), FX link, ER / NR asset mask and animation. DS2 generator rows add Spawn States.

Field context menu: attribute info, copy and paste position / rotation / scale, search for this value (`map/propsearch`), copy name or type, add to the property filter.

Sections of the pane (`MapPropertySections.cs` remembers open state):
- Summary: type, map ID and alias, name (rename with or without references), "Name From Model" `{model}_{nnnn}` with matching instance ID (ER, NR `InstanceID`; AC6 `TypeIndex`), community name
- Properties
- Compare with Vanilla (starts closed; Revert per field and Revert Object), from `MsbDiff`
- References to, Referenced by (`PropInfo_ReferencesTo/ReferencedBy.cs`)
- Param jumps (`PropInfo_ParamJumps.cs`), ConnectCollision info (ER), region Connection, NR small base attach

**In Rust** generate one static table per type from the C#: `FieldDesc { name, type, default, attributes, read_only, hidden_index }` in declaration order, plus `get(path) -> Value` and `set(path, Value)`. Names and casing must equal the C# property names, because meta XML, mass edit, search, column settings and `map/propsearch` all use them. Everything the C# does by reflection (rows 1-5 above, search, diff, change type, columns, checks) then works on `FieldDesc` and `Value`. The UI asks for a property tree as JSON and sends edits by path.

### 6.1 MSB metadata (`Smithbox.Data/Assets/MSB/{GameDir}/Meta/{Root}/{Type}.xml`, 522 files)

```xml
<MSBMETA XmlVersion="0">
  <Self Wiki="..." />
  <Enums><Enum Name="X"><Option Value="0" Name="..." /></Enum></Enums>
  <Field><EntityID AltName="" Wiki="" ParamRef="" ... /></Field>
</MSBMETA>
```

- Key `{Root}_{Type}` from the C# type: `MSBE.Part.Enemy` is `Part_Enemy`, `MSB.Shape.Box` is `Shape_Box`, `BTL.Light` is `BTL_Light`, DS2 params `Param_{ParamType}`. The type's own file overrides the shared `{Root}_{Root}` file field by field.
- Attributes read: AltName, Wiki (`\n` escapes), ParamRef and FmgRef (comma lists), Enum, IsBool, Padding, Unknown, Obsolete, Hidden, ParticleAlias, SoundAlias, FlagAlias, TalkAlias, EsdRef, SpawnStates, ModelNameLink, ArrayProperty, IndexProperty, PositionProperty, RotationProperty, ScaleProperty, EntityIdentifier. MapRef and SpecialHandling are parsed but unused. RefGroup, EldenRingAssetMask, Refs and IsPadding occur in files but are never read.
- Files ship unchanged. The type names in Rust must map back to these keys.

## 7. Views and features

| Feature | File |
|---|---|
| Menus: File (save, Allow Unmodified / Automatic Save, Check Maps Before Saving, Stop on Warnings, Check Maps Now), Edit (undo, undo all, redo, history, copy, paste, duplicate, delete, transform and reorder tools), View (Windows or Tabbed Panels, tools, Map Information for ER / NR, multiple views, viewports), Filters | `MapEditorScreen.cs` |
| Views, windows, dock layout, splits. Windows mode: Map List, Map Contents, Properties, Tools, Viewport, Map Data. Panels mode: Left Panel, Right Panel | `GUI/MapEditorView.cs`, `Framework/MapViewHandler.cs` |
| Viewport window, placement orb | `GUI/MapViewportView.cs`, `Framework/MapViewportHandler.cs` |
| Map List: loaded, pinned, unloaded groups; search; aliases; load, save, unload, unload all, paste here, load related (ER), load eight neighbours (tiles, ER / NR), pins, copy ID; ctrl / shift multi-select; NR variation filter; Chalice (`m29_`) and `aep` toggles; saved regex Map List Filters; progress and save errors | `GUI/MapListView.cs` |
| Map Contents: tree, flat and by-type modes; six name display modes; aliases; visibility icons; vanilla colours; reveal of selection; light atlas menu; context menu | `GUI/MapContentView.cs`, `GUI/MapEntityTypeCache.cs` |
| Map Contents search | `Framework/MapContentTreeSearch.cs` |
| Map Data: categories per game, table with chosen columns, in-place cell edit, sort, quick filters, issue and used-by columns, New button, overview with counts, placement and changes | `GUI/Map Data/*` |
| Tool window, its tabs and tool list | `GUI/MapToolWindow.cs` |
| Map picker used by tools | `GUI/MapTargetPicker.cs` |
| Viewport filters: by object kind, by region type, presets, collision Low / High / FallProtection | `Framework/BasicFilters.cs`, `RegionFilters.cs` |
| Shortcuts | `Framework/MapShortcuts.cs` |
| Generate break data (`GenerateBreakData`; `GenerateNavigationData` has no caller) | `Framework/MapActionHandler.cs` |
| Vanilla comparison (Unmodified, Modified, Added) | `Framework/MapVanillaCompare.cs`, `MsbDiff.cs` |

Rules that are easy to miss:
- A loaded or pinned map is never hidden by a search or filter. Right-clicking a map outside the selection selects just it. Map lists sort by ID.
- Map search: an even run of 4 or more digits also matches with underscores (`m605255` finds `m60_52_55`), never across group borders. An invalid or slow regex filter is reported once and matches nothing.
- NR variation is the tens digit of the last segment of an `m60` ID: 0 base, 1 Mountaintop, 2 Crater, 3 Rotted Woods, 4 Forsaken Hollows, 5 Noklateo; `_99` maps have none.
- Contents search: `|` separates alternatives, `+` or `;` joins terms, `!` negates. Terms: plain text or `name:` (name or alias), `type:X`, `modified`, `added`, `prop:Name[index] op value` with `= != < > <= >=`. A dotted path is followed as typed; a plain name is searched on the type, then in its structs, nearest first. Bools take 1/0 or true/false, enums name or number, numbers use a full stop (one comma allowed), Vector3 `x,y,z`. Exact toggle. Malformed terms show a message.
- `MsbDiff` pairs entries by list and name (the k-th of a name with the k-th), skips index fields that shadow a name, compares to depth 8.
- Map Data default columns: up to four of ModelName, EntityID, EntityData.EntityID, Common_EntityID, NPCParamID, ThinkParamID, TreasurePartName, ItemLotID, PartName, RegionName, Position that the type has, plus NR placement fields. Custom columns are kept in the settings under `MapDataEditor_EntryView_Columns` by C# `Type.FullName` (for example `SoulsFormats.MSBE+Part+Enemy`): keep that key.

### 7.1 Cross-editor links (`Framework/MapCommandQueue.cs`)

`map/load/{mapID}`; `map/select/{mapID}[/{name}[/{MsbEntityType}]]`; `map/idselect/{enemy|region|...}/{mapID}/{entityID}`; `map/propsearch/{field}/{value}[/selectFirstResult]`; `map/sessionpreview/{mapID}/{variation|any}`; `map/placebase/{baseMap}/{attachMap}/{region}`.
A link to an unloaded map loads it and completes afterwards; it is dropped after two minutes. Outgoing links go to the Param, Text, ESD, FX, Model and Texture editors with their own commands.

### 7.2 NR and ER placement logic (`Framework/Nr*.cs`, `ConnectCollisions.cs`, `Connections/*`)

- `NrPlacementFilter` decides whether a part or region exists in a session: `Variation` (with `VariationAlsoPlus10` for assets in m16_00 and m19_00), `RandomAppearParamID` against RandomAppearParam slots, and scenario key triples. `NrPlacementIndex`, `NrPatternSites`, `NrAttachPointLocator` and `NrSmallBasePlacement` answer where small bases go. They need params and MapInfo.
- `ConnectCollisions` holds the ER rules (at most 16 targets, 4 foreign areas, open world areas 50-88, allowed load levels and world states).
- `MapConnections_ER` builds tile offsets from WorldMapLegacyConvParam with hard-coded fixes for m13, m15 and m60_00; `MapConnections_NR` does the same for NR tiles. They also list neighbours and related maps by `MapConnectionRelationType`.

## 8. JSON and asset files that must stay compatible

Written with `System.Text.Json`, indented, fields included. Unknown properties are ignored on read. Object name files use relaxed escaping (non-ASCII written as is).

| File | Shape |
|---|---|
| `{Project}/.smithbox/Project/Map Object Names/{mapID}.json` | `{ "Name", "Entries": [ { "ID", "Name" } ] }`; the folder replaces the bundled `Assets/MSB/{Game}/Map Object Names` |
| `{Project}/.smithbox/MSB/Map Groups.json` | `{ "List": { mapID: { "MapID", "Groups": [ { "GUID", "Name", "Objects": [] } ] } } }`; created when missing |
| `{Project}/.smithbox/MSB/Map List Filters.json` | `{ "Entries": [ { "ID": guid, "Type", "Name", "Entries": [] } ] }`; created when missing |
| `{Project}/.smithbox/MSB/Display Groups.json` | `{ "Presets": [ { "Name", "Groups": [uint] } ], "LastUsed" }` |
| `{Project}/.smithbox/MSB/Pinned Maps.json` | `{ "Maps": [] }` |
| `Assets/MSB/{Game}/Spawn States/*.json` (DS2, DS2S, 229 each) | `{ "id", "name", "states": [ { "value", "name" } ] }`; override in `{Project}/.smithbox/Assets/MSB/{Game}/...` |
| `Assets/MSB/{Game}/Asset Masks/*.json` (ER, NR) | `{ "model", "section_one": [ { "mask", "name" } ], "section_two", "section_three" }`; same override |
| `Assets/MSB/{Game}/SpeedTreeAssets.json`, `GrassAssets.json` | `{ "Entries": [] }` |
| `Assets/MSB/AC6/namelist.csv` | used by `Tools/Actions/EntityRenameAction.cs` |
| `Assets/MSB/compass.dds` | used by the renderer's fallbacks |

Settings are about 150 keys in `src/Smithbox.Program/Application/Settings/MapEditorSettings.cs`; keep key names and defaults. The `EntitySelectionGroup` JSON types are unused.
