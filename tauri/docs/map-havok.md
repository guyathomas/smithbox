# Port map: Havok, Behavior and Animation editors

Part 1 of 2: the editors. [Part 2](map-havok-2.md): remaining formats, developer tools, dead code, work packages and the
file coverage table. Paths are under `src/Smithbox.Program/` unless they start with `src/`. `HE` = `Editors/Havok Editor`,
`BE` = `Editors/Behavior Editor`, `AE` = `Editors/Animation Editor`. Line counts are C# lines. This is a survey by
reading: nothing was built or run. C# comments cite `Claude/Documentation/*.md` and `Claude/Tools/*` files that are not in
this checkout.

## 1. The three editors

| Editor | Screen | Games | Lines |
|---|---|---|---|
| Havok Editor | `HE/HavokEditorScreen.cs` (`behaviorMode: false`) | ER AC6 NR DS3 SDT BB DS2S DS1 DS1R DES DB_NT DB (not DS2) | 36,988 |
| Behavior Editor, Havok graphs | the same class, `behaviorMode: true`, hosted by `BE/BehaviorEditorScreen.cs` | the same without AC6 | (above) + 892 (`BE/Viewport`) |
| Behavior Editor, AC6 `.bhv` | `BE/BehaviorEditorScreen.cs` -> `BE/GUI/BhvEditorView.cs` | AC6 | 5,833 |
| Animation Editor | `AE/AnimationEditorScreen.cs` | ER NR DB_NT DB AC6 SDT DS3 BB DS1R DES (by SDK: 5.x and 2014-2019 except DS2S; no writer for hk2010) | 14,081 |

Per-game switches live in `EditorConditions` and `HavokProfile.FromGame`. Profile of each game (SDK, container):
DES 5.x packfile (big endian; the Havok 5.1 files use `DES_51`), DS1 2010 packfile, DS1R 2015 tagfile, DS2 2012 packfile, DS2S/BB/DS3
2014 packfile, SDT 2016 tagfile, ER/NR/DB_NT/DB 2018 tagfile, AC6 2019 tagfile. ER also ships 2016 files, so a file is
read by its own header, never by the project's profile alone.

## 2. Data model on top of sb-havok

sb-havok gives `HavokDocument { profile, info, objects: ObjectGraph, root, compendium, source }`. Differences from the C#
that every package here meets:

- **Identity.** C# keys everything by object reference (selection, undo, parent map, open tree nodes). In Rust an address
  is `ObjectId` + field path; inline structs (`hkbStateMachine::TransitionInfo`, name list entries) belong to their parent
  and have no id of their own. Undo is "old/new `Value` at an address"; list insert/remove must be its own operation so
  later addresses can be fixed up. Objects dropped from the graph stay in the arena unwritten, so undo of a delete is a
  pointer restore.
- **Names.** sb-havok field names have no `m_` ("bones"). Metadata, aliases, bookmarks and C# source use `m_bones`. Type
  names in aliases/bookmarks/meta come from .NET: `hkbStateMachine+StateInfo` (hk2018), `hkbStateMachineStateInfo` (HKX2).
  `HE/JSON/HavokMeta.cs` normalises (strips `HKLib.hk2018.`/`hk2019.`/`HKX2.`, `+`, `.`). Write one mapping helper and use
  it at every JSON or text-file boundary; keep the on-disk spelling.
- **Cross-SDK code.** The C# reads all behaviors by reflection on field names, so one implementation covers 2014-2019.
  Record access by name gives the same in Rust. An absent field is normal, not an error.

### Bank, files, saving (`HE/Data/HavokBank.cs`, 2,031)

- `HavokCategoryMode`: None, Animation, Behavior, Character, Map_Collision, Asset_Collision, Navmesh, Cutscene,
  Part_Collidable, Rumble. **These spellings are used in commands and alias filenames.**
- Files come from `Project.Locator.Havok{Animation,Behavior,Character,Collision,Navmesh,Cutscene,Part,Rumble,Asset,Script}Files`
  (`Editors/Project Editor/ProjectFileLocator.cs` l.430-925):

| Category | Files |
|---|---|
| Animation | same entries as time acts (anibnd) |
| Behavior | `behbnd` not in sd archives; BB: `/chr/cNNNN.anibnd` whose name has no `_`, listing only `*.hkx` not under `/hkx/` |
| Character | `chrbnd`; DS2/DS2S `/model/chr/*.bnd` |
| Map_Collision | `hkxbhd` under map (DS2/DS2S: `/model/map*`); DES/DS1: loose `.hkx` |
| Asset_Collision | `geomhkxbnd` under `/asset`; older `objbnd` under `/obj`; DS2 `/model/obj*.bnd` |
| Navmesh | `nvmhktbnd` (games with `MapNavmeshLayout.NvmHktBnd`) |
| Part_Collidable | `partsbnd` under `/parts`; DS2 `/model/parts*.bnd` |

- A binder is BND3/BND4/BXF3/BXF4 by its header. Map collision is a pair `.hkxbhd` + `.hkxbdt`, written together
  (`ProjectFS.WritePair`). A loose `.hkx` is a one-file container written back uncompressed as itself.
- **Compendium**: the binder entry whose name contains `.compendium` (maybe DCX); passed to the reader only when
  `HavokFile.Sniff(bytes).UsesCompendium`.
- Wrapper: `HavokFileWrapper { Key, Document, Edits: EditState }`. Loading again keeps loaded and dirty wrappers. Wrappers
  in undo history or a view's selection are pinned and never evicted.
- **Save**: modified files of the selected binder; the selected file too when "Allow Unmodified Save" is on. **SaveAll**:
  every dirty binder. A binder that is in several categories is written once. Untouched entries keep their bytes; an entry
  ending `.dcx` is recompressed with its own DCX type. Serialization happens on the UI thread, compression and writing on a
  worker (`BackgroundSave`/`SaveJob`); an edit made meanwhile stays dirty (`EditState.BeginSave`/`ClearIfUnchanged`).
- After a save: validate the behavior graphs (log warnings only), append to the name tables (2.3), clear the Map Editor's
  `HavokCollisionBank`, save the config.

### Binder file actions (Havok Editor file list; `HE/Actions/HavokBinderAction.cs`, `HE/Utilities/HavokBinderUtils.cs`)

Staged on an in-memory working binder and undoable until Save (snapshots before/after): Copy, Paste (unique name, next free
ID, keeps flags and compression, takes unsaved edits), Delete, Rename (plain file name only; invalid characters
and taken names refused, case-insensitive), Insert `.hkx`/`.dcx` (folder, flags and compression of the last file), Export
(immediate), Copy Name, Compress to DCX (type of an existing entry, else the game default; appends `.dcx`), Change
Compression. Not offered for loose files. Default DCX type: AC6 KRAK_MAX; ER NR DB_NT DB KRAK; DS1 DS1R DS2 DS2S
DFLT_10000_24_9; DS3 BB DFLT_10000_44_9; SDT DFLT_11000_44_9; DES EDGE. After rename/delete, selections are re-keyed.

### Undo (`HE/Actions/*`, 665)

One history per view. Undo/redo first navigates to the file or binder it changes and logs it. `IHavokFileAction.ChangesStructure`
makes every view rebuild outlines, symbols and compare state. Actions: change field, add/remove list entry, compound,
delegate, binder snapshot. `ViewportHavokChangeField` (in `HavokChangeField.cs`) is the Map Editor's version and marks the
map's collision file dirty.

### 2.1 Metadata: `src/Smithbox.Data/Assets/HAVOK/{hk2018,hk2014}/*.json`

One file per class: `{ Type, NameField, SupportVariableBindings, Fields: [{ Field, Name, Description, IsRawData, ParamRef,
ProjectTypes[], ClipGeneratorFlags, AnimationInternalID, EventID, VariableIndex, StateID, AnimationName, AnimationID }] }`.
Loaded by `Editors/Common/Data/CommonData.cs`. Folder order by SDK: 2014 -> hk2014; 2016/2018/2019 -> hk2018; 2015 -> hk2018, hk2014;
2010/2012/5.x -> hk2014, hk2018. `ProjectTypes` limits a field to the listed games.

### 2.2 Aliases, templates, bookmarks (must stay compatible)

- **Aliases**: built in `Assets/HAVOK/Aliases/{GAME}/*.json`; project `{project}/.smithbox/Project/HAVOK/Aliases/*.json` (same file
  name replaces the built-in one). Name: `{Category}-{BinderFilename}-{file name without its two extensions}.json`. Content
  `{ "Path": internal path, "Aliases": [{ "ID", "Name" }] }`, indented, relaxed escaping.
- **Templates**: `Assets/HAVOK/Templates/{GAME}/*.json` (ER only: AshOfWar, GameEventPlayer, NewIdle, NpcAttackSlot, NpcEvent,
  WeaponMoveset) and `{project}/.smithbox/Project/HAVOK/Templates/*.json` (same name replaces). Read case-insensitively, comments and
  trailing commas allowed. Fields: Name, Description, Kind ("Category" | "State"), File, OffsetTypes[], Category / Reference /
  Id / Count / Step `{Default, Min, Max, Required}` (defaults 0,0,999; -1,-1; 0,0,999999; 1,1,100; 1,1,1000), Groups
  `[{Name, Description, Default, Ids[]}]`, Notes[] with `{Category} {Reference} {Ids}`, StateMachine, TemplateMatch (regex),
  Snippet with `{Id}`. Reader `HE/Data/HavokBehaviorTemplates.cs`.
- **Bookmarks**: `{project}/.smithbox/BehaviorBookmarks.txt`, tab separated: Binder, File, TypeName, Name, Ordinal, Label. An object
  is found again by type, `m_name` and its ordinal in the walk (`HavokObjectLocator` in `HE/Utilities/HavokBehaviorScan.cs`), so the
  walk order must equal the C#'s.

### 2.3 Name tables (`HE/Data/HavokBehaviorNameTables.cs`, `...NameTableText.cs`)

On a behavior save, names missing from `/action/eventnameid.txt`, `variablenameid.txt` and `statenameid.txt` are appended.
Existing bytes are kept; only `Num  = N` is raised. New line: id padded to 4 characters, ` = "name"`, the file's own line
ending; next id = max(Num, highest id) + 1; names with a quote are skipped; a file without a `Num` line is left alone.
Text is handled as bytes with UTF-8 names. Skipped if the game has no such file or `BehaviorEditor_Update_Name_Tables` is off.

### 2.4 Scripts

`HavokScriptIndex` pairs `action/script/*.hks` by name: `X.hkx` with `X.hks`, `c9997`, the character's `cXXXX.hks` and `cXXXX_*.hks`. Compiled
scripts (nearly all vanilla ones) are decompiled by the vendored HksDecompiler; a save writes **source text**. A decompile
with misplaced bytecode must refuse to save (it would drop code). `Assets/HAVOK/Script Annotations/{game}.json`:
`{ Source, Exe, Env: [{ Id, Name, Comment, Takes, Returns, Handled, Official }], Act: [...] }`; `Assets/HAVOK/Script Docs/{game}.json`
feeds hover and completion. Both exist for DB_NT, DS3, ER, NR, SDT.

### 2.5 Vanilla colours (`HE/Data/HavokFieldCompare.cs`)

The game's copy is read once in the background and paired with the live graph by walking both from the root (same field, same
index). Unpaired = Added; value differs = Modified; a class/array/list is Modified when anything below differs. Rebuilt
after each edit. This is separate from `HavokBehaviorDiff` (2.6), which pairs by identity.

### 2.6 Behavior services (no UI)

| Service | File (lines) | Notes |
|---|---|---|
| Symbols: event/variable/property/animation names, binding sets, clips, selectors, modifiers, parent map, outline nodes, states | `HE/Data/HavokBehaviorSymbols.cs` 954, `_Events` 150 | Names read live; parent map rebuilt on structural edits. Walk order is load-bearing (bookmarks, cloner, first match) |
| Binding paths | same | `field`, `field:index`, `a:0/b/c`; no `m_`, case-insensitive; at most 3 levels |
| Animation index per character | `HavokAnimationIndex` 240 | TAE ids + anibnd files (`cXXXX`, `_divNN`, `c0000_aXX_`), background, saved files only |
| File index, scan with scopes File/Binder/Modified/All | `HavokBehaviorFileIndex` 105, `HavokBehaviorScan` 455 | open and dirty files from memory, others on workers with progress and cancel |
| Validator | `HavokBehaviorValidator` 215 | index fields in range, parallel lists same length, unique state ids, clip internal id matches name (2018), binding path resolves. **Vanilla files report nothing** |
| Cloner | `HavokBehaviorCloner` 197 | objects referenced from outside the subtree stay shared; transition effects always shared; inner sharing kept |
| Diff and change index against vanilla | `HavokBehaviorDiff` 421, `HavokBehaviorChangeIndex` 336 | identity by name/type/copy number, as DS3 and SDT repeat event names |
| Operations | `HE/Utilities/HavokBehaviorOperations*.cs` 3,102 + merge 839 | each returns one compound action or a reason; new objects copy a sibling's values |
| Three-way merge | `HE/Data/HavokBehaviorMerge.cs` 1,341 | base = vanilla, ours = saved project file, theirs = picked file. Keyed lists; a plan with conflicts, inserts, removals (unticked when ours changed), reorders |
| Pose layers | `HavokBehaviorPoseLayers` 420 | which clips play beside a clip, resolved by variable defaults |

Rules inside Operations worth a test each: adding an event grows the name list and `hkbEventInfo` list; a vector variable's
word value is an index into the quad list, a pointer's into the variant list; new state id = highest + 1; a new clip's
internal id reuses the entry of the same animation or appends a path copied from an existing one with category folder and
file replaced; animation names are `aCCC_IIIIII` (category size 1,000,000) or `aCC_IIII` (10,000) for DES/DS1/DS1R; DS3 has no
internal animation id and uses the character file's asset names (`hkbCharacterStringData.m_animationBundleNameData[0].m_assetNames`,
`HavokBehaviorOperations_Character.cs`).

## 3. Havok Editor and Havok Behavior Editor features

### 3.1 Windows (`HE/GUI/HavokEditorView.cs` 513 builds the dock layout; `HE/Framework/HavokViewHandler.cs` 189: several views)

| Window | File | Features |
|---|---|---|
| Category List | `HavokCategoryView` 78 | Havok mode only; Behavior is left out |
| Binder List | `HavokBinderView` 348 | filter, aliases, full path, vanilla status, cog menu, jump |
| File List | `HavokFileView` 1,009 | filter, aliases, multi-select, binder actions, collision filter all/l/h/f |
| Behavior file list | `HavokFileView_BehaviorList` 363 | behavior mode: one list of every behavior file; support files hidden by default |
| Contents, any file | `HavokFileOutlineView` 293 + `Data/HavokFileOutline` 261 | lazy tree of objects through inline structs |
| Contents, behavior | `GUI/Behavior View/*` | 3.2 |
| Graph | `HavokStateMachineGraphView` 941 | 3.3 |
| Script | `HavokScriptView` 645 | 3.5 |
| Properties | `HavokPropertyView` 1,515, `Framework/HavokPropertyDecorators` 709 | 3.4 |
| Tools | `HavokToolView` 110 | behavior tools (3.6); Character Reloader in both modes |
| Viewport, Animation | `BE/Viewport/*` | behavior mode only |

Behavior mode and Havok mode have separate settings for Allow Unmodified Save, Allow Automatic Save and the tool window
(`Application/Settings/HavokEditorSettings.cs`, `BehaviorEditorSettings.cs`, `Interface_{Havok,Behavior}Editor_*`). Shortcuts: Save,
Undo, Redo, Copy, Paste, Duplicate, Delete, `HavokEditor_Navigate_Back`/`_Forward` (`HE/Framework/HavokShortcuts.cs`).

### 3.2 Behavior views (`HE/GUI/Behavior View/`)

`HavokBehaviorView` 654 hosts the category list, breadcrumb, Used By, and pending jumps. Categories: Outline
(`HavokOutlineView` 748: generator/state tree, history, optional modifiers), Animations (`HavokAnimationTableView` 402: id by category
against time acts and HKX files; missing ones shown, not an error; NR differs at l.179), Clip Generators 296, Animation
Selectors 178, State Machines 178, Variables 345, Events 696 (+ script uses 165), Modifiers 242.

Actions, `HavokBehaviorActionsView*.cs` 2,524, each one undo step, dialogs apply only on Apply: Add Animation, Clone State, Add
Transition (new event allowed, wildcard), Add/Duplicate/Delete Variable, Bind Variable, Remove Binding, Duplicate
Generator/Clip, Delete Generators, Add/Delete Events, Delete Transition, Unlink, Copy/Paste, paste into another file, New
Action, Register in Behavior, modifier enable/duplicate/delete/add, bookmark toggle.

### 3.3 Graph

States as nodes, transitions as links, an "Any" node for wildcards, auto layout, find state, drag between pins to add a
transition, double-click to enter a sub-machine, selection synced with Properties. `BE/GUI/BhvGraphWindow.cs` (801) is the AC6
version with a node budget and focus 1/2/All neighbours. Both use imnodes; port them as one web widget.

### 3.4 Properties

Reflection tree of the selected object: scalars, enums, flags, vectors, quaternions, matrices, strings, pointers, lists
(add/remove), property bags. Search by name and `val:` value search with subtree matching. Vanilla colours. Context menu
copies name, type, description. Options: community names, type column, raw data fields, auto-open tree, property bags. A
Community Name box per object writes the alias. Fields not in the file's own type registry, or limited by `ProjectTypes`,
are hidden. Decorators: event / variable / state index as a filtered name combo with "Show in Events"; variable binding row;
script row (jumps to the HKS line); animation row (opens the time act); ParamRef row; clip generator flags; "Set to Free ID".

### 3.5 Scripts

Code editor for the paired script: edit, save, find, function list, annotate (`env(1116, 100)` -> `env(GetSpEffectID, 100)`, names
defined at the top so the file still runs; `HavokScriptAnnotations` 368), check (`HavokScriptCheck` 352: runs the top level in a Lua 5.2
interpreter with stand-ins for engine functions; reports syntax errors, load errors, overwritten functions, nil env/act ids),
hover (`HavokHoverDocs`) and completion (`HavokCompletionSource`).

### 3.6 Behavior tools (`HE/Tools/`)

Search 269; Mass Edit 519 + 594 + planner 394 (reuses the Map Editor's `MsbMassEditStep` operators); Changes 303 (list and
revert against vanilla); Bookmarks 114; Templates 782 (two planners: category sets and states); Variable Assignment 910 +
planner 475; Merge 860; Problems 199; Character Selector / Preview (viewer).

### 3.7 Commands and links

In (`HE/Framework/HavokCommandQueue.cs`): `hkx/select/{category}/{binder name}/{file name}` (file matched by its name alone, with or
without extension); `behavior/select/{binder}/{file}`; `behavior/register/{character}/{id,id,...}` (from the Time Act and Animation
Editors; picks the c9997 file, else the character's own, else the first). Out: `tae/select/...`, `param/select/-1/{param}/{row}`.
No sender of `hkx/select` was found in C#; keep it for links.

Other users of this backend: `Utilities/MCP/Tools/Mcp{Behavior,BehaviorEdit,BehaviorTemplate,Havok,Check}Tools.cs`,
`Editors/Param Editor/Tools/Row Name Generator/RowNameAnimationIndex.cs`, `BE/Viewport`, `AE/Data/AnimationBehaviorUse.cs`. So keep
operations free of UI state.

## 4. AC6 Behavior Editor (`.bhv`)

Format `src/Andre/SoulsFormats/SoulsFormats/Formats/BHV.cs` (711): states, transitions, conditions, animation records, raw blobs.
`BE/Utils/BhvLayout.cs` is the table of known fields per version and file kind; unknown bytes stay editable as hex.

- **Files**: every behbnd is loaded whole (`BhvBank`, `BhvBinderWrapper`). Save re-reads the project's behbnd (BND4, DCX_KRAK_MAX) and
  replaces only the bytes of changed `.bhv` entries.
- **Enums**: `Assets/PARAM/AC6/Tdfs/{ActionTypeEnum, ActionAiTypeEnum, ActionSoundTypeEnum, AtkActionTypeEnum, LocalActionTypeEnum}.tdf`
  (Shift-JIS; sb-params reads them).
- **Edits**: `BhvValueChange`, `BhvBytesChange`, `BhvStructureChange` (snapshot). States and animations are only appended; deleting one
  renumbers known references (`BhvIndexRemap`) after a confirmation that lists what changes (`Framework/BhvStructureEdits.cs`).
- **UI**: file list, state list, transitions (Game Order = last to first), animations, structure, properties (typed table and
  hex with an inspector), graph. **Tools**: Search, Used By, Problems (`BhvChecks`), with File/Binder/All scopes.
- **Baseline**: 2,068 vanilla files, 0 errors, 434 missing-TAE warnings in 22 files. Needs game files.
- Command: `behavior/select/{behbnd}/{file}[/{state index}]`. MCP: `McpBhvTools.cs` 661.

## 5. Behavior viewport (`BE/Viewport/`, 892)

`BehaviorViewer` plays the selection's clips on a character with its blend layers (`HavokBehaviorPoseLayers`); `BehaviorCharacter` loads the
behbnd's character, model and clips; c0000 is dressed through `ModelCharacterPreview`. Settings: Auto Load Character, Play On
Select, Root Motion.

## 6. Animation Editor

### 6.1 Data model

An `EditableClip` (`Utilities/Havok/EditableClip.cs`) holds one local pose per whole frame per transform track, float tracks, root
motion (xyz + turn about the up axis) and layers of offset keys. **Immutable**: an edit makes a new clip and
`AnimationClipEditAction` swaps it (`AE/Framework/AnimationEditActions.cs`). `Baked` applies the layers. Playback samples between frames
with lerp and slerp.

**Save is not Export.** Save writes work files (6.3). Export bakes into the anibnds: re-read from the project, DCX type kept, objects
and assets have the anibnd nested in their container, new ids inserted sorted by id, deletions last, then clips reopen.
Markers in the clip list: `*` unsaved, `+` saved but not exported, `(new)`. The export keeps the old file's binding,
annotation tracks and property bag (`HavokClipWriter`).

Clips by game: DES wavelet/delta/interleaved (big endian), SDT and DS3 also `hkaQuantizedAnimation` (cutscenes), the rest spline
compressed. DS2 is morpheme and unsupported. Character clips encode with THREECOMP40 rotations and the character tolerances
in `SplineEncodeSettings`; cutscene cameras use tighter ones.

### 6.2 Windows and tools

| Part | File |
|---|---|
| Characters / Objects or Assets tabs (background scan for ones with clips) | `AE/GUI/AnimationCharacterListView` 251 |
| Clips: filter, Used Only (`Data/AnimationBehaviorUse`), group by category, duplicate, rename, delete, open time act | `AnimationClipListView` 604 |
| Clip tool: trim, retime/speed, reverse, mirror, smooth, splice, range remove/hold/retime, revert, Save as New ID, make or retime the time act entry, register in behavior | `AnimationClipView` 739 |
| Viewport, transport controls | `AnimationViewportWindow` 605, `AnimationViewportControls` 183 |
| Skeleton overlay: joints, onion skin, bone trail, root path, ghost of the anibnd or vanilla clip | `AnimationSkeletonOverlay` 694 |
| Bone gizmo | `AE/Framework/AnimationBoneGizmoTarget` 250 |
| Timeline: ruler, keys (multi-select, drag, ease, copy, delete), layers, read-only time act events; Space, arrows, Home, Escape | `AnimationTimelineView` 1,298 |
| Curves: turn and move channels of the selected bone; Result or offset mode; keys are drag handles; ease per key, no tangents | `AnimationCurveView` 438 |
| Bones: tree, visibility, offset keys, IK, multi-bone, clipboard | `AnimationBonesView` 1,178; Selection Sets 292 |
| Root Motion 324, Transition 250, Batch 212, Layers 336, Constraints 218, Pose Library 411, Configuration 124 | `AE/Tools/` |
| Retarget (from another game or character, bone map table, presets) | `AnimationRetargetTool` 883, `GUI/AnimationRetargetMapTable` 119, `Data/AnimationRetargetSource` 332 |
| FBX import/export, Reimport | `AnimationFbxTool` 808 |
| Export Check, Gravity Warning (root motion against TAE gravity events) | `AnimationExportCheck` 161, `AnimationGravityWarning` 88, `Data/AnimationGravityCheck` 215 |
| Quick bar, tool window sections | `AnimationQuickBar` 78, `AnimationToolLayout` 81, `AnimationToolWindow` 63 |

Shortcuts: `AnimationEditor_{Apply,Zero}_Key_{First,Current,Last}_Frame`, `_Copy_Pose`, `_Paste_Offsets`, plus the shared ones and gizmo
cycling. Settings: `Interface_AnimationEditor_*` in `Application/Settings`.

### 6.3 Work files (must stay compatible): `{project}/.smithbox/Animations/`

- `{set}/Work.json`: `{ Version: 1, Clips: [{ Name, Template, Exported, Import: { Path, Take, Handedness, RootMotion, MissingBones,
  Retarget, RootNode, RootBone } | null }], Deleted: [] }`
- `{set}/{clip}.keys.json`: `{ Version: 2, Clip, FrameCount, Ease, ActiveLayer, Layers: [{ Name, Weight, Mute, Solo, Mask?: [bone],
  Tracks: [{ Track, Bone, Keys: [{ Frame, Rotation[4], Translation[3], Ease? }] }] }] }`. Version 1 has `Tracks` at the top: read it as
  one layer. Root track bone name `(root motion)`. Ease: Linear, Smooth, Hold.
- `{set}/{clip}.base.bin`, gzip: `SBAW`, int version 1, float FrameDuration, int BlendMode, int tracks, int float tracks, int frames,
  TrackToBone (int count + i16s), FloatTrackToSlot (same), per frame per track T 3f, R 4f, S 3f, then floats per frame, Up vec4,
  Forward vec4, int root count + vec4s.
- `{set}/Selections.json`: `{ Version: 1, Sets: [{ Name, Bones[] }] }`; `{set}/Poses.json`: `{ Version: 1, Poses: [{ Name, From, Frame,
  Offsets: [{ Bone, Rotation[], Translation[] }] }] }`
- `Retarget/{sourceGame}_{sourceSet}-{targetSet}.json`, or `File_{key}-{targetSet}.json` with key `{safe root}_{count}_{fnv1a:x8}` (hash over each
  bone name + `|`): `{ Bones: { target: source | "" }, Scale, RootMotion, MasterOffset[3], LevelFirstFrame }` plus a derived
  `Offset` the C# also writes.

`AE/Data/AnimationWorkStore.cs` (528) is the reader and writer of all but the retarget presets (`AnimationRetargetTool`).

### 6.4 Links

In: `animation/open/{character}[/{full id}]`. Out: `behavior/register/...`, `tae/select/...`, `tae/addevent/...`, `tae/copyanim/{set}/{from}/{to}`,
`tae/retimemap/{set}/{id}/{TimeMap.ToCommand}`. Reads TAE templates `Assets/TAE/{GAME}`, `Defs/Character.xml`, aliases.

`Utilities/Havok` is shared: Time Act Editor (combo bake, retime), Cutscene Editor (actors, camera, clip length, encoder), Model
Editor (character scale, rig). `Renderer/Animation/{AnimationPackage 454, HavokAnimationData 663, ModelAnimator 546, ModelRig 712}` and
`AnimationPreviewPanel` 676 are the playback side and belong to the renderer map; `havok-anim-codec` gives them the decoded clips.

## 7. Havok geometry shared with the Map and Model Editors

- `src/Havok/Havok.Shared` defines SDK-independent views (skeleton, binding, animation, body, shape, nav mesh); the per-SDK
  `Classes/*/Manual/*.cs` implement them. In Rust these become functions over `Record`, with an SDK switch only where layouts differ.
- **Reading**: `CollisionGeometry` 510 turns any shape into triangles (compound, compressed, extern, convex, box, capsule, MOPP
  meshes). Used by the Collision Editor, Edge Editor, navmesh generation, model collision, map port and renderer resources.
- **Building**: `HavokCompressedMeshBuilder` 831 (sections of at most 127 primitives and 255 vertices, packed AABB trees),
  `ConvexHullBuilder` 453 (96 points at most), `MassPropertiesBuilder`, `PolytopeConnectivity`, `MoppCompiler`/`MoppCode`,
  `HkpMeshShapeRebuild` 525 (DES, DS1, DS1R, DS2S), then per-SDK wrappers. Callers: `Editors/Map Editor/Tools/Collision Editor/*`,
  Model Editor `ModelCollisionTool*`, `Port/PortPhysics*.cs`, `Port/Ds3ErMapPort.cs`.
- **Nav meshes**: `NavMeshEdit` (348 views + 360 implementations), caller `NavigationHavok.cs` in the Map Editor.
- `HE/Utilities/CollisionMaterialPicker.cs` (HitMtrlParam rows), `HavokCollisionMaterials.cs`, `CollisionShapeInputs.cs`, `HavokShapeGenerator.cs`
  live in the Havok Editor but only the Map and Model Editors call them.
