# Text and scripting editors: port brief (1 of 2)

Covers the Text, EMEVD, ESD, Time Act, Lua, Gparam, Cutscene and Sound editors, `Interface/CodeEditor`, `src/DSLuaDecompiler` and the
formats they need that aren't in Rust yet. Work packages, dead code and coverage: [map-script-2.md](map-script-2.md).
Shared services (projects, VFS, settings, aliases, undo, saving, command queue): [map-core.md](map-core.md); this file only adds to it.

Paths are under `src/Smithbox.Program/Editors/<X> Editor/` unless they start with `src/` or `Assets/` (= `src/Smithbox.Data/Assets/`).
The user guides in `Guides/<X> Editor.md` describe every window in plain words: read the guide of your editor first.
C# sizes: Text 21,299; EMEVD 18,937; ESD 18,348; Time Act 33,743; Lua 14,407; Gparam 22,503; Cutscene 15,816; Sound 7,260; CodeEditor 6,498;
DSLuaDecompiler 16,636; MQB 1,259; ESDDLSE 484; EDD 539.

## 1. What all eight editors share

- **Shape.** `<X>Data` owns `PrimaryBank` (project over game) and, in some, `VanillaBank`; a bank lists its files at setup from `Project.Locator`
  and reads each on first use, often on a worker. `<X>EditorScreen` holds the menu bar, commands and save; `<X>ViewHandler` holds the views
  (View > Add New View). Each view has its own selection, windows and `ActionManager`; all views share the bank.
- **Edits.** Every edit is an `EditorAction`. Values apply when the field is left; Escape cancels (EMEVD, ESD) or keeps typing (script view, §10).
  Actions hold object references in C#; in Rust use stable ids (map-core §8).
- **Dirty state.** Most files use `UndoEditState` (undoing back to the saved state is clean); Text and Gparam wrappers use `EditState` semantics.
- **Saving.** Serialise on the main thread, compress and write in a `SaveJob`, clear dirty in the callback only if the file wasn't edited since.
  A failed file stays unsaved. Binders are always **read again** and only the edited entries replaced, so entries nobody touched keep their bytes.
  The DCX type is the source's; ESD also honours `ProjectUtils.SaveCompression`. Output goes to `GetFilesystemForWrite` (project folder).
- **Deletes** never erase: on save the project file moves to `<project>/.backup/<yyyy-MM-dd_HH-mm-ss>_deleted/<VFS path>` (ESD, Lua, Cutscene);
  a deleted or reverted file the game ships then reads as the game's again.
- **Colours.** `VanillaStatus` None/Unchanged/Modified/Added: file level from `VFS.FileStatus`, then item by item against the vanilla copy, computed
  lazily on a worker.
- **Settings** are the members of `src/Smithbox.Program/Application/Settings/<X>EditorSettings.cs`, stored flat under their own names
  (`EmevdEditor_Structured_View`...). `*_Allow_Unmodified_Save` lets Save write a clean file; `*_Allow_Automatic_Save` includes the editor in autosave.
- **Merge.** Text, EMEVD, ESD, Time Act and Gparam (and FX) merges have one shape: source (Project = 0, Mod Folder = 1, File/JSON = 2; Gparam also
  Transfer Export = 3), analysis on a worker (a newer analysis drops the older result), three-way against vanilla (two-way without it), an item
  tree with kind (Added, Changed, Conflict, RemovedByThem), a choice per item (Unresolved, Mine, Theirs, and NewID in EMEVD/ESD), conflict mode
  (KeepMine 0, TakeTheirs 1, AskEach 2), filters, optional removals (off by default), Apply as one undo step, and stale-target detection.
  `<X>FullModMerge` (EMEVD, ESD, TAE, Gparam) are editor-free static adapters the Param Editor's Full Mod merge calls (`param-merge-full-mod`):
  bytes in, bytes out, mine's compression, removals never taken, false when unreadable so the caller merges the whole file.
- **Links out** go through the command queue as strings. All verbs this area takes and sends are in §11.

## 2. Text Editor

**Games:** all. Containers: `.msgbnd` (BND3 in DES, DS1, DS1R; BND4 later) whose `.fmg` entries are keyed by **binder id**; or loose `.fmg` (DS2, DS2S;
sub-categories `bloodmes`, `talk`, else `common`). Banks: Primary, Vanilla, Aux (other projects by name). Only the primary language loads at
setup, the others in the background with a lock per container.

| Feature | File |
|---|---|
| Containers by language, hide unused/obsolete, community names | `GUI/TextContainerList.cs`, `Enums/TextContainerCategory.cs`, `TextCategorization.cs` |
| Files, grouped by Base/DLC and domain | `GUI/TextFileList.cs`, `Enums/CategoryGroupings.cs`, `JSON/FmgDescriptors.cs` |
| Entry list: filter by id/text, `modified`, `unique`; multi-select; context menu | `GUI/TextEntryList.cs`, `Framework/TextMultiselection.cs` |
| Contents: Title/Summary/Description/Effect together, Add missing entry, reference column (vanilla or a language), markup preview, unclosed tag warning, wrap | `GUI/TextContents.cs`, `TextMarkupPreview.cs`, `Framework/TextEntryGroupManager.cs`, `Utils/TextReferenceLookup.cs` |
| Create (Insert), with amount and incremental template | `Tools/TextEntryCreatorTool.cs` |
| Duplicate (Ctrl+D), with options (Alt+D); copy, paste, paste as new; delete with confirm; revert | `Framework/TextActionHandler.cs`, `GUI/TextDuplicatePopup.cs`, `Utils/TextEntryClipboard.cs` |
| Edit Selection: set, prefix, suffix, find and replace | `GUI/TextBulkEditPopup.cs` |
| Find (Ctrl+F), Global Search and its export, Mass Edit with preview | `GUI/TextFindMenu.cs`, `Tools/GlobalTextSearch.cs`, `GlobalTextReplacement.cs` |
| Language Sync, Translation Coverage | `Tools/TextLanguageSyncTool.cs`, `TextCoverageReport.cs` |
| Data Transfer, quick export, import preview, stored export list, FMG dump | `Tools/FmgExporter.cs`, `FmgImporter.cs`, `TextDataTransferTool.cs`, `TextStoredExportList.cs`, `TextImportPlan.cs`, `FmgDumper.cs` |
| Merge; Edit History; reloader (running game) | `Tools/TextMerge.cs`; `TextUndoHistory.cs`; `FmgReloader*.cs` |

**Rules**
- Hidden as unused: ER `item`, `menu`, `item_dlc01`, `menu_dlc01`; NR `item`, `menu`; DS3 `item_dlc1`, `menu_dlc1`. Names: Item, Menu, Sell Region,
  Blocked Words, with "- DLC n"; DES adds "[Compressed]".
- Primary language is stored per game in `TextEditor_Primary_Language_<GAME>` (one member per game; see the settings file for the names).
- Every edit invalidates the `TextFinder` index (`Tools/TextFinder.cs`). Param, Cutscene, EMEVD, ESD and `AliasHelper` ask it for text by role and id, so it
  belongs to the backend package. Saving refreshes the Param Editor's text cache.
- `Utils/TextUtils.cs` has a golden test: `src/Smithbox.Tests/TextUtilsGoldenTests.cs` + `Golden/TextUtils.golden.txt`. Also `FmgDescriptorRegistryTests`.

**Assets.** `Assets/FMG/<GAME>/Text Entry Groups.json` `{Groups:[{Name, Slots:[{Meaning, FmgID}]}]}` (at most 10 slots; meaning "Title" is special; label key
`TEXT_GroupSlot_<Meaning>`). `Fmg Descriptor Registry.json` `{ProjectType, Languages:[{Abbreviation,Language,LanguageKey}],
Containers:[{FullName,SimpleName,ContainerName,VariantName,DisplayName,Obsolete}], List:[{ID,DisplayName,Domain,SecondaryDomain,Container,Role,Variant}]}`.
The C# asks for `FMG Descriptor Registry.json`; **the file on disk is `Fmg ...`, so match case-insensitively on Linux**. DB and DB_NT have none.
`Assets/FMG/Templates/*.json` `{OrderID,Name,LocalizationKey,ApplyAsPrefix,Amount,IncrementID,Entries[]}`.

**Exports.** `<project>/.smithbox/Workflow/Exported Text/<name>.json`, or the folder in `TextEditor_DataTransfer_Export_Directory`; the list reads both.
`{Name, SourceContainer?, SourceCategory?, FmgWrappers:[{Name, ID, Fmg}]}`: indented, fields included, relaxed encoder (non-ASCII as itself),
UTF-8 without BOM; comments skipped on read; older `\uXXXX` files load too. Names: invalid characters become `_`, trailing dots, spaces and `.json` are
stripped. Deleting moves the file into `Archive/` beside it, with `yyyyMMdd-HHmmss` on a clash. Search export: `{Entries:[{ContainerName,FmgName,EntryID,EntryText}]}`.

**Reloader** (Windows): ER `item_dlc02`/`menu_dlc02`; NR `item_dlc01`/`menu_dlc01`; AC6 `item`/`menu`; DS3 `*_dlc2` else `*_dlc1`. Allocates a block in the game, copies
the FMG, fixes its pointer at +0x18 and swaps the slot; optional send on save.

## 3. EMEVD Editor

**Games:** all but DES and DB. `/event/*.emevd(.dcx)`, `.dcx` preferred; `.emeld` names beside them in DS1, DS1R, BB, DB_NT (read only). **DS2, DS2S:** `.emevd`
entries inside `enc_regulation.bnd.dcx`: save re-reads the regulation from disk (keeping saved params), replaces only those entries, writes it decrypted, and
makes `.bak` when `Project_Enable_Backup_Saves` is on. Sort: `common`, `common_func`, other `common*`, maps.

| Feature | File |
|---|---|
| File and event lists, event commands, aliases | `GUI/EmevdFileList.cs`, `EmevdEventList.cs`, `EmevdEventCommands.cs`, `Framework/EmevdEventOps.cs`, `Data/EmevdAliases.cs` |
| Script as blocks; Structured View (skips, gotos, switches as nesting); drag and drop | `GUI/EmevdBlockView.cs`, `EmevdStructureEditor.cs`, `Framework/EmevdStructure.cs`, `EmevdStructureEdit.cs`, `Data/EmevdControlFlow.cs` |
| Script as text | `Framework/EmevdCode.cs`, `EmevdCode.Read.cs`, `GUI/EmevdCodeView.cs`, `EmevdCodeLanguage.cs` |
| Properties with names, enums, links and pickers per role | `GUI/EmevdProperties.cs`, `EmevdArgEditor.cs`, `EmevdRoleLinks.cs`, `EmevdRolePicker.cs`, `Framework/EmevdValueRoles.cs` |
| Calls shown inline (`common_func` MustSub) | `Framework/EmevdInline.cs` |
| Search, Mass Edit, Used By, Palette, Problems, Templates | `Tools/*`, `Framework/EmevdMassEdit.cs`, `EmevdChecks.cs`, `EmevdTemplates.cs`, `EmevdTemplateFill.cs` |
| Comments; Merge | `Data/EmevdComments.cs`; `Tools/Merge/*` |

**Rules**
- Starting an event resolves in order: own file, `common_func`, `common`. DS2 uses `SpEffectMustSub`.
- Structural edits that would break a jump are refused with a reason. An event's code text must round-trip exactly to the same instructions, otherwise its text
  view is read-only. The text applies when the editor is left, and before save and undo.
- Text names: PascalCase from the layout name, else `i<bank>_<id>`; event parameters `X0_4` (offset, size); comments `#`.
- A MapId value 0xAABBCCDD reads as `mAA_BB_CC_DD`.
- Arg roles: None, Entity, EventFlag, Param, Text, MapId, MapPart (with `RoleType` and `RoleSelector`).

**Assets.** `Assets/EMEVD/Layouts/<GAME>.json` (DS1, DS1R, DS2, DS2S, BB, DS3, SDT, ER, NR, AC6, DB_NT) `{Game,Notes,Classes:[{Bank,Name,JapaneseName,Instructions:[{ID,Key,Name,
JapaneseName,Confidence,Source,Exe,NameSource,Warnings,Uses,Lengths[],RepeatLastArg,Args:[{Offset,Type,Name,JapaneseName,Enum,Default,Format,Optional,Inferred,
Role,RoleType,RoleSelector}]}]}],Enums}`. `Assets/EMEVD/Templates/<GAME>.json` `{Game,Notes,Templates[]}`. `Assets/EMEVD/Names/*.tsv` isn't read at run time.

**Project files**
- Templates: `<project>/.smithbox/Project/EMEVD/Templates/<GAME>/<name>.json`, one `EmevdTemplate` each: `{Name,Category,Description,Source,Copies,RestBehavior,
  Lines:[{Bank,ID,Args(hex),Layer?}],Parameters:[{Line,Target,Source,Size,UnkID}],Fields:[{Name,Role,RoleType,Default,Uses:[{Line,Offset,Type}]}]}`; indented,
  enums as names, nulls left out. Removing one moves it to `.archive/<name>_yyyyMMdd_HHmmss.json` beside it.
- Comments: `<project>/.smithbox/Project/EMEVD/Comments/<file>.json` `{eventId:{anchor:text}}`, anchor `event` or an instruction index, default encoder (`\uXXXX`).
  Written only with the file's save (or when it is clean); anchors that no longer resolve are kept.
- Aliases: MapNames for files, Events keyed `file:id`, saved at once.

## 4. ESD Editor

**Games:** all but DB. `esd`, `talkesdbnd`, `chresdbnd`, `menuesdbnd`; `.edd` files give DS2 machine and state names. BND4 by magic, else BND3. Kinds by path: Talk,
Chr, Menu, Event/AI (`/ezstate/` with that prefix), Other. **DES** files are DLSE (`ESDDLSE`), converted to and from the ESD model
(`Framework/EsdDlseConvert.cs`), which keeps the source so data the ESD model lacks is restored; edits DLSE can't hold are refused. A loose DES file counts only
with magic `DLSE\0\2\0\3`.

| Feature | File |
|---|---|
| Files: duplicate, rename, new ESD, duplicate binder | `GUI/EsdFileList.cs`, `Data/EsdContainerOps.cs`, `Framework/EsdBinderEntries.cs` |
| Machines, their callers and aliases | `GUI/EsdMachineList.cs`, `Tools/EsdCalledByTool.cs` |
| States as blocks, or Code view (if/elif/else structure) | `GUI/EsdStateView.cs`, `Framework/EsdStructure.cs`, `EsdStructureEdit.cs`, `EsdLayout.cs` |
| Machine as text | `Framework/EsdScript.cs`, `GUI/EsdCodeView.cs`, `EsdScriptLanguage.cs`, `Framework/EsdHoverDocs.cs` |
| Tests as text; expression decode and encode | `Framework/EsdExprText.cs`, `EsdExpr.cs` |
| Properties, links per role, conditions shared between transitions (`shared xN`) and Make Unique | `GUI/EsdProperties.cs`, `EsdRoleLinks.cs`, `Framework/EsdEdits.cs`, `EsdRoles.cs` |
| Search (also EMEVD), Palette, checks, comments, Merge | `Tools/*`, `Framework/EsdSearch.cs`, `EsdChecks.cs`, `Data/EsdComments.cs`, `Tools/Merge/*` |

**Rules**
- Save: read the binder again (or the template of a new one), then `EsdBinderEntries.Apply`: entries sorted by name, ids counting up from the first, path prefix and
  flags shared. Untouched entries keep their bytes. The plain twin beside a `.dcx` is written when it exists (DES). New DES binders use DCX_EDGE.
- Script text: `def x11(arg0):`, `state 0:`, `if`/`elif`/`else`/`always`, `goto`, `stop`, `pass`, `return`, `while`/`exit`. Machine `x<n>` has id 2147483647 - n, others are `m<id>`.
  Machines whose text didn't change keep their objects, and unchanged expressions their bytes.
- Expression text: `GetEventFlag(1234) == 1 && f57(0) != 1`; floats `1.5f`; registers `r0`..`r7`; the A6/B7 marker bytes are merged back from the old expression.

**Assets.** `Assets/ESD/Catalogues/<GAME>.json` `{Game,Source,Kinds:[{Kind,Commands:[{Bank,Id,Name,OldNames,Args:[{Name,Type,Role,Enum,Optional,Comment}],Seen}],Functions,Enums}]}`;
hover docs `Assets/ESD/Docs/<GAME>.json` (map-core §7). **Project:** `<project>/.smithbox/Project/ESD/Comments/<container>.json` `{esdName:{machineId:{anchor:text}}}`, anchors `12`,
`12/entry/0`, `12/c1/c0`, `12/c1/p2`. Aliases: EsdFiles, EsdMachines (`t101006000:1`).

## 5. Time Act Editor

**Games:** all but DS2, DS2S. Sources: `/chr/*` anibnds with no `_` in the name; objects or assets with a nested anibnd (found by a background scan); AC6 behbnds (Behavior tab, no
animation). DES, DS1, DS1R use BND3 or BXF3 (BHD + BDT pair, written together). Time act names are `a` + digits as in the source. Animation ids:
category size 1,000,000, or 10,000 in DES, DS1, DS1R.

| Feature | File |
|---|---|
| Sources, time acts, animations: create, duplicate, copy, paste, change id, import, export, rename, revert | `GUI/TimeActSourceWindow.cs`, `TimeActSelectionWindow.cs`, `TimeActAnimationSelectionWindow.cs`, `Framework/TimeActEntryActions.cs`, `TimeActAnimationActions.cs` |
| Timeline: rows, drag, zoom, Add Event, copy and paste, playhead | `GUI/TimeActGraphWindow.cs`, `Framework/TimeActEventActions.cs` |
| Properties of time act, animation, event; param, sound and alias links | `GUI/TimeActPropertiesWindow.cs` |
| Playback, root motion, capsules, masks, opacity, weapons, behaviour layers | `Framework/TimeActPlayback.cs`, `TimeActEventDisplay.cs`, `TimeActRootMotionDisplay.cs`, `TimeActMaskDisplay.cs`, `TimeActWeaponDisplay.cs`, `TimeActBehaviorLayers.cs` |
| Effects, floor effects, bullets, sounds, camera rumble | `TimeActEffectPlayback.cs`, `TimeActFloorEffects.cs`, `TimeActMagicDisplay.cs`, `TimeActSoundPlayback.cs`, `TimeActRumblePlayback.cs` |
| Tools: Filters, History, Search (Local, Global), Mass Edit, Merge, Combo Builder (bakes an HKX), Simulation | `Tools/*` |
| Register in Behavior (ER, NR, DS3, SDT) | `Framework/TimeActBehaviorRegistration.cs` |

**Rules**
- A source can be open in one view only. Animations that import another's events are read-only, with a button to go to the owner.
- HKX files made by Duplicate, import or the combo bake are held and written into the closest anibnd on save.
- Before saving, `TimeActSaveCheck` lists problems with Fix, Save anyway, Cancel. More than 999 time acts per source don't load in most games.
- `TimeActEditor_Save_Krak_As_Deflate` (ER only) writes Kraken files as Deflate.

**Assets.** `Assets/TAE/<GAME>/Defs/{Character|Object}.xml` (event templates; Object for DS1 `o*`), `Enums/<Key>.json`, `Meta/<Def>.json`
`{Events:[{ID,Event,Simulation,AnimationBase,AnimationStep,Fields:[{Field,ParamRef,Alias,ProjectEnum,BehaviorRef,IsBool,Obsolete,Separator,DefaultValue}]}]}`,
`Annotations/<Language>/<Def>.json`, `Groups.json` `{Game,EventsNeedGroups,Groups:[{EventType,GroupType,DataType,Count,Share}]}`. DS1R reads the DS1 folder, DB_NT the DB folder. The annotation language
is `ParamEditor_Annotation_Language`.

## 6. Lua Editor

**Games:** DES, DS1R, BB, DS3, SDT, ER, NR, AC6, DB_NT. `.luabnd(.dcx)` binders. Kinds by name: `_battle`, `_logic`, `aicommon`, map (`^m\d\d(_\d\d_\d\d_\d\d)?$`), Other. Goal id: the number before the first
`_`; character `c{first four of six digits}` (430000 is c4300). ER, NR and DB_NT have one binder per goal; SDT, BB, DS3, DS1R one per map; DES one per world. DES holds source text and no `.luagnl`/`.luainfo`.

| Feature | File |
|---|---|
| Files by kind; New, Duplicate, Delete script | `GUI/LuaFileList.cs`, `Framework/LuaScriptCommands.cs`, `Data/LuaBank.cs` |
| Script view and editing: completion, hover docs, go to definition, readable local names | `GUI/LuaScriptView.cs`, `Framework/LuaCompletionSource.cs`, `LuaHoverDocs.cs`, `LuaDefinitionIndex.cs`, `LuaNames.cs` |
| Outline, Global Search | `Tools/LuaOutline.cs`, `LuaGlobalSearch.cs` |
| Battle Simulation: chance of each act for a situation, play an act or the goal, interrupts | `Tools/LuaBattleView.cs`, `Framework/LuaBattleGoal.cs`, `LuaSituation.cs`, `LuaSimulation.cs`, `LuaInterrupts.cs`, `LuaNpc.cs` |
| Viewport, First Person fight, filters | `GUI/LuaViewer.cs`, `LuaActPlayer.cs`, `Framework/LuaTimeAct.cs`, `Tools/First Person/*`, `Tools/LuaViewportFiltersTool.cs` |

**Rules**
- A script shows as source, or decompiled from Lua 5.0 bytecode. If the output contains "was not used in code generation" or "using already code-generated block" it is **Incomplete** and read-only.
- Save writes edited scripts as Shift-JIS text, or bytecode with Compile on Save (binder must have a `.luagnl`); other entries keep their bytes. Refused on a syntax error, an
  unencodable character or an incomplete decompile. Scripts already in Shift-JIS with trailing 0x5C bytes need them doubled before compiling (`LuaCompile.EscapeTrailBytes`).
- `.luagnl` is rebuilt: distinct globals in binder order; for bytecode the SETGLOBAL names, main function first, then depth first. `.luainfo` goals are added, changed or removed. Entry ids: scripts from 1000 up, `.luagnl` 1000000,
  `.luainfo` 1000001. A new binder copies its template binder with the stem replaced.
- Undo is per script text. Creating and deleting files isn't on the undo stack.

**Assets.** `Assets/LUA/AI Methods.json`, `Assets/LUA/Docs/<GAME>.json`.

**Compiler.** `src/DSLuaDecompiler/LuaCompiler` calls native `lua502.dll` (Windows x64 only): `luaL_loadbuffer`, chunk name `@<entry>.lua`, then `luaU_dump`. The port should build in Lua 5.0.2 (MIT), so it works on
every system. Match the DLL's dump header (type sizes and number format).

**Decompiler.** Pass order is code, in `Lua50Decompiler.cs` lines 799-835 and `HksDecompiler.cs` lines 1329-1367; some passes loop until nothing changes. The four local changes in `VENDORED.md` matter: Shift-JIS strings,
unfolded SETLIST printed as `t[1], t[2] = a, b`, no `Debugger.Break`. Measured in C#: nearly every vanilla script decompiles and recompiles, most byte-identical (`EditorConditions.cs` lines 136-157 has counts per game), so the port can be held to the same.

## 7. Graphics Param Editor

**Games:** all but DES, DS1, DS1R. `.gparam(.dcx)` and `gparambnd` (BND4 holding an entry with the file's stem). Files are matched by name and extension. Save writes the same path, then clears the Map Editor's fog and lighting
caches and the viewports' environments.

| Feature | File |
|---|---|
| Files: aliases, Copy As, Delete (project copy) | `GUI/GparamFileList.cs` |
| Groups and Fields: names, descriptions, add missing (one or all), delete | `GUI/GparamGroupList.cs`, `GparamFieldList.cs`, `Utils/GparamConstructUtils.cs` |
| Values: id, time of day, value editors, colour picker, duplicate, delete | `GUI/GparamValueList.cs`, `GparamPropertyEditor.cs` |
| Search (Local, Global); Mass Edit with preview | `Tools/Search/*`; `Tools/MassEdit/*` |
| Copy, Paste, Paste Special, Export, Import | `Tools/Transfer/*`, `Tools/GparamDataTransferTool.cs`, `Tools/GparamJSON.cs` |
| Merge; viewport preview of a map; reloader | `Tools/Merge/*`; `GparamUniverse.cs`, `Framework/GparamMapEnvironment.cs`; `Tools/Memory/*` |

**Rules**
- A value's slot is (ID, TimeOfDay) and is unique in a field. Adding or removing values must keep the parameter extras (`GparamUtils.RebuildParamExtras`).
- The map shown for `mAA_BB_CCWW`: `mAA_BB_00_00`, else the first of the area ending `_00`, else the first map that uses the area's GPARAMs. Needs the Map Editor and Vulkan.

**Transfer JSON** (clipboard and files): `{Format:"Smithbox.Gparam", Version:1, Kind:"Gparam|Group|Field|Values", Game, Source:{File,Group,Field}, FieldType, Items[]}`; indented, nulls left out. A field item carries `"$type"`:
sbyte, short, int, long, byte, ushort, uint, ulong, float, double, bool, vec2, vec3, vec4, color, string (FieldType uses the same words). Vectors are `{X,Y,Z,W}`, colours `{R,G,B,A}`, byte arrays base64 (empty string for none). A newer
version is refused; files without `Format` are the old bare form and must still import (`ParseLegacy`). Paste modes: file ReplaceAll or Merge; group and field MatchKey, AddMissing, ReplaceSelected; values InsertAfter, ReplaceSelection, ReplaceById.

**Assets.** `Assets/GPARAM/Annotation Languages.json` `{Languages:[{Name,Folder}]}`; `<GAME>/Gparam Annotations/<Folder>/*.json` `{ID,Name,Description,IsObsolete,Fields:[{ID,Name,Description,Type:"FloatField",Enum,IsBoolean}]}`, which are
also the definitions used to add missing groups and fields; `<GAME>/Gparam Enums/*.json` `{Key,Names:[{Language,Text}],Options:[{Key,Names}]}`; `Assets/Gparam Reloader/<GAME>/<exe version>.json` (AC6, DS2, DS2S, DS3, ER, NR, SDT; byte patterns and offsets as strings).

## 8. Cutscene Editor

**Games:** DS3, SDT, ER, AC6, NR (`cutscenebnd`; DS3 `remobnd`). A binder holds one MQB and a Havok file per cut actor group. 30 frames a second. The code also lists BB `remobnd`, but the editor is off there.

| Feature | File |
|---|---|
| Cutscenes and cuts: new, starter, copy, rename, delete, map choice | `GUI/CutsceneListView.cs`, `Data/CutsceneData.cs`, `Framework/CutsceneStarter.cs`, `CutsceneStructureEdits.cs` |
| Timeline: play, loop, play through, add, drag, duplicate, delete events | `GUI/CutsceneTimelineView.cs`, `Framework/CutsceneEdits.cs`, `Data/CutsceneTemplateIndex.cs` |
| Properties, community names, links | `GUI/CutscenePropertiesView.cs`, `CutsceneParameterLinks.cs`, `Data/CutsceneMeta.cs` |
| Change a cut's length; camera keys (Offset, Keyed), Key From View, import a camera clip | `GUI/CutsceneLengthDialog.cs`, `Framework/CutsceneLength.cs`, `CutsceneCameraKeys.cs`, `CutsceneCameraEdit.cs`, `CutsceneCameraClipImport.cs` |
| Cut Placement; Actors (list, remove, add from the map or as New DummyEnemy) | `Tools/CutscenePlacementTool.cs`, `Tools/CutsceneActorsTool.cs`, `Framework/CutsceneActorBuilder.cs`, `CutsceneActorEdits.cs` |
| Viewport: map backdrop, actors, vertex animation, fades, subtitles, effects, sounds, gizmos | the rest of `Framework/`, `GUI/CutsceneViewport*.cs` |

**Rules**
- Name `sAA_BB_CCCC`, played by EMEVD as the number AABBCCCC (s10_00_0020 is 10000020); path `/cutscene/<name>.cutscenebnd.dcx`. Names are checked against the list, the project and the game.
- MQB resource types: 1 model/actor, 15 and 16 fades, 27 and 28 subtitles, 103 effect, 135 sound, 189 texture animation, 265 offset placement.
- A Havok file is keyed `cutNNNN/aNNNN`; the binder id of a new one is cut and actor number run together (`cut0090\a0010.hkx` is 900010).
- Save: serialise the MQB, bake camera keys into copies of **the game's own** Havok files (never onto an earlier bake), rebuild the binder's entries, write with its own DCX type. **Never through the regulation path**: old builds encrypted every
  BND4 of DS3, ER, NR and AC6, and the reader still repairs such files.
- Camera keys: `<project>/.smithbox/Cutscenes/<cutscene>.json` `{Version:1, Cameras:{"cutNNNN/aNNNN/camNNNN":{Mode,Format,Keys:[{Frame,Position:[3],Rotation:[3],Fov,Interpolation}]}}}`; enums as names, angles in degrees. Moves and is deleted with its cutscene.
- New DummyEnemy also edits the map (Map Editor action and dirty flag).

**Asset:** `Assets/CUTSCENE/MQB Meta.json` `{Fields:[{Field,Name,Description}], Patterns:[{Pattern,Name,Description}]}` (has blank lines, plain JSON).

## 9. Sound Editor

**Games:** all but DES, DB. FMOD (DS1 to SDT): `.fsb` (FSB4, FSB5; DS3 and SDT music encrypted with the game's key), `.fev` (RIFF FEV 0x450000, or bare FEV1 0x3D0000), DS2 `/sound/*.bnd` binders of both.
Wwise (ER, NR, AC6, DB_NT): `.bnk` (BKHD v135, v150; DIDX, DATA, HIRC, STID), streamed `.wem`, `soundbanksinfo.mobnkinfo` (magic `SBI\0`).

| Feature | File |
|---|---|
| Banks, sounds, events, properties | `GUI/*`, `Data/SoundContainer.cs`, `SoundData.cs`, `SoundFevCatalog.cs` |
| Play, pause, seek, loop, volume, play on select | `Playback/*`, `GUI/SoundPlayerBar.cs` |
| Export WAV and `.wem` | `Data/SoundExport.cs` |
| Search in every bank; find by id from other editors | `Tools/SoundSearchTool.cs`, `Data/SoundIndex.cs`, `src/Smithbox.Program/Editors/Common/Decorators/SoundReferenceHelper.cs` |
| Aliases: Sounds list, saved at once | `Data/SoundNames.cs`, `Formats/SoundNameRules.cs` |
| Revert to Vanilla (Wwise) | `Data/SoundEdits.cs`, `SoundMediaMap.cs`, `Actions/ReplaceSoundAction.cs`, `Formats/WwiseBankWriter.cs` |

**Rules**
- Replacing a sound with your own is **switched off** in the UI; only `SoundImport.Vanilla` (the revert) and `WemWriter.PluginIdFor` are reached. The rest of both files is needed only if the switch comes back.
- Names: `Play_s000806100` or `c107001001b` carry sound id 806100, 107001001 (leading zeros dropped), the key params, TAE and aliases use. A bare number is tried with every letter in use. Wwise ids are FNV-1 hashes of lower-case names; names come from
  `Assets/SOUND/Wwise/{Events,Banks,Media}.txt` (`#` comments; Media is `id<TAB>path`).
- Files of the ER, NR and AC6 `sd` archives have no folder in the VFS (`/cs_c2010.bnk`); in the project they live in `/sd/`. ER marks all sd entries unvalidated: accept them if the VFS has the file.
- Language folders: enus, ja, eus, jpjp, frfr, dede. An edit is keyed by media id and language, and saving rewrites every bank of that language holding the media, and the streamed `.wem`.
- Decoding runs `vgmstream/vgmstream-cli` (`-m -I` for info as JSON; WAV on stdout), reading a temp file in `<temp>/Smithbox/Sound/<sha1 16>.<ext>`.

## 10. Code editor (`src/Smithbox.Program/Interface/CodeEditor`)

A custom ImGui editor; in the web UI use one shared component over a stock editor (CodeMirror 6 fits) instead of a port. Behaviour to keep: text is **committed when the editor is left** if it changed (click elsewhere, Escape, Save, hidden), never reverted
by Escape, except where `EscapeReverts` is set (text boxes); Escape first closes the find bar, extra cursors, the selection. Also: several cursors, Ctrl+F and Ctrl+H, toggle comment, duplicate and delete line, folding that survives a text refresh, matching brackets, completion list with docs,
hover docs, line markers, Ctrl+click links (`IsLink`, `LinkClicked`), extra context menu items, word wrap, visible whitespace, read-only with a marked current line, and `FitHeight` text boxes where Tab leaves the field.

Languages: `LuaLanguage` (Lua, HKS), `HtmlLanguage` (FMG markup), and the EMEVD and ESD languages in their editors. Users outside this area: Havok script view, File Browser preview, Param comparison and export, Map load list, plus `Interface/UI.cs` settings.

## 11. Commands (exact strings)

| Taken | Sent by |
|---|---|
| `text/select/<category>/<container>/<fmg>/<entry id>`; if the container isn't found, `_dlc02`, `_dlc2`, `_dlc01`, `_dlc1` are tried | Param, EMEVD, ESD, Cutscene, Text tools |
| `emevd/search/<value>`; `emevd/select/<file>[/<event id>[/<line>]]` | ESD, Cutscene (`search`; `select` has no sender) |
| `esd/search/<value>`; `esd/select/<container>[/<esd>[/<machine>]]` | EMEVD, `EsdReferenceHelper` (Map, Param) |
| `tae/select/<chr>/<full id>`; `tae/retime/...`, `tae/retimemap/<chr>/<id>/<old:new;...>/...`; `tae/addevent/<chr>/<id>/<type>/<first field>/<start>/<end>`; `tae/copyanim/<chr>/<from>/<to>` (`Framework/TimeActCommandQueue.cs`) | Animation, Havok, Behavior, FX, Lua |
| `lua/select/<binder>[/<script>[/<line>]]` | no sender in C# (keep for links) |
| `gparam/view/<file>[/<group key>[/<field key>[/<value id>]]]` | Cutscene, File Browser |
| `cutscene/select/<name>[/<cut index>]` | no sender in C# (keep for links) |
| `sound/find/<id>`; `sound/select/<path with \|>[/<subsong>]`; `sound/event/<path with \|>/<event>[/play]` | Param, TAE, Cutscene, File Browser |

Group and field keys can contain spaces and other text, and the C# splits on `/` without escaping: keep that, but pass typed arguments inside the new app.
Sent to others: `map/load`, `map/idselect/<kind|any>/<map>/<id>`, `param/select/<-1|new>/<param>/<id>`, `fx/select/<id>`, `animation/open/<chr>/<id>`, `behavior/register/<name>/<ids>`.
