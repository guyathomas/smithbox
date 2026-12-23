# Core map: application shell and shared services

The brief for porting the C# shell and everything the editors share. Paths are under `src/Smithbox.Program/` unless they start with `src/`. Line counts are C# lines. The C# is the reference: read the named file before porting, this document only says what matters and where it is.

- This file: §1 architecture, §2 start-up, §3 settings, §4 projects, §5 VFS, §6 file dictionaries, §7 metadata, §8 edits and undo, §9 saving, §10 editors and cross-links, §11 per-game differences, §12 traps.
- `map-core-2.md`: §13 feature inventory by window, §14 game memory, §15 MCP and Soapstone, §16 dead code, §17 work packages, §18 file coverage.

## 1. How the C# program is put together

One process, one SDL window, ImGui immediate mode. `Smithbox.cs` owns the loop; `ProjectOrchestrator` owns the projects; each `ProjectEntry` owns a `ProjectVFS`, a `ProjectFileLocator` and a `ProjectEditorHandler`; the handler owns shared data (`CommonData`, `ProjectData`, `TextureData`, `MaterialData`, `ParamData`...) and one `EditorScreen` per enabled editor. All editor state is touched on the UI thread only. Workers read files and write already serialised bytes.

What the port must preserve is the ownership, the single-writer rule and the files on disk. What it must not copy is the frame loop: no per-frame polling, no "read the whole model each frame". Rust owns the documents, the undo stacks and the files; the web side holds view state and asks for windows of data.

Suggested homes (the shared-architecture step decides): `sb-project` (VFS, descriptor, locator, metadata, project load), `sb-edit` (undo, edit state, save), `sb-settings` (config, themes, keybinds, localization), `sb-app` (Tauri host, editor registry, command bus, tasks, logs), `ui/` (web shell and widget kit).

The single-UI-thread rule translates to one owner per project (a mutex or an actor task). MCP, Soapstone, autosave and web commands all go through it, as `McpMainThread` does today.

## 2. Start-up and shutdown

Sources: `src/Smithbox.Vulkan/Program.cs`, `Smithbox.cs`, `Application/Startup.cs`, `Utilities/AppDataFolder.cs`, `Application/CrashRecovery.cs`, `Utilities/CrashLogFile.cs`.

Order: crash handler → `Startup.json` → localization → logging → settings, theme, keybinds → window and renderer → orchestrator (reads the project list, auto-loads) → MCP and Soapstone servers. The working directory is set to the executable's folder; `bin` is added to PATH.

**App data folder**: `%LocalAppData%\Smithbox\v3` (Linux `~/.local/share/Smithbox/v3`). The Rust app must use the same folder so existing projects and settings appear. On the first v3 launch every folder of `Smithbox\` except `v3`, `v3.copying` and `Crash Logs` is copied to the staging folder `v3.copying`, then renamed to `v3`.

| Path under the app data folder | Content |
|---|---|
| `Configuration/Startup.json` | Read before anything else |
| `Configuration/Configuration.json` | All settings |
| `Configuration/Interface.json` | The user's theme colours |
| `Configuration/Keybinds.json`, `Mousebinds.json` | Bindings |
| `Projects/{GUID}.json` | One project descriptor each |
| `Data/Param Deltas` | Param Editor |
| `Recovery/` | Crash saves when the project folder can't be written |
| `Crash Logs/` | Only if `<exe>/Crash Logs` can't be written |

`Startup.json`: `SetProgramLanguage` (bool), `Program_Language` ("English"), `System_Enable_Soapstone_Server` (true). Unreadable: copied to `.bak`, defaults used.

Arguments: `--render-snapshots` (developer), `--mcp-capture <GAME> ...` (headless MCP, map-core-2 §15).

Main loop facts that are behaviour: frame rate = clamp(`Viewport_Frame_Rate`, 20, 240) when focused, 20 when not; window title `"{ProjectName} - {version}"` or `"Smithbox - {version}"`; changed settings are written once a second; high-priority log events open a dialog when `Logger_Enable_Log_Popups` is on; closing the window asks about unsaved changes first. The version comes from `src/Version.props`.

**Crash**: the auto-load flag of a project that crashed while loading is cleared, so the next start works. Unsaved work of every open project is then saved with the editors' own save code to `<project>/.recovery/yyyy-MM-dd_HH-mm-ss/` (fallback `<app data>/Recovery/<time> <project name>`), with `About these files.txt`, by redirecting the project VFS (`RealVirtualFileSystem.RedirectWrites`) and temporarily changing `Descriptor.ProjectPath`. The crash log is `Log yyyy-M-dd--HH-mm-ss.txt`. In Rust: a panic hook plus a catch at each command boundary. A panic in one command must not lose the documents, so keep them outside the panicking task and don't poison them.

## 3. Settings storage

Sources: `Application/CFG.cs`, `Application/Settings/*.cs` (25 sections), `Application/ConfigFiles.cs`, `Interface/UI.cs`, `Interface/Localization.cs`, `Keybinds/*.cs`. Test: `src/Smithbox.Tests/CfgFormatTests.cs`.

### 3.1 Configuration.json

One flat JSON object. The sections (`CFG.Current.Interface`, `.MapEditor`, `.Project`...) exist only in C#; each member is written at the top level under its own prefixed name (`Interface_UI_Scale`, `MapEditor_...`, `Project_...`, `GFX_...`, `Logger_...`, `Mcp_...`, `DEVKIT_...`). `CFG` itself holds only `Param_Export_Delimiter` (default `,`; empty or `|` is replaced by the default). Unknown keys are kept and written back (`AdditionalData`, `JsonExtensionData`): never drop them, as both programs share the file. After loading: old `MapEditor_PrimaryGrid_*` keys are migrated (`ViewportGridSettingsMigration`), UI scale is clamped to 0.5–4, font size to 8–32, rail icon scale to 0.5–3.

A one-to-one Rust struct with `#[serde(flatten)]` for unknown keys works; use the C# member names as they are. Note each default from the section file, not from memory. Defaults that matter most (`Application/Settings/ProjectSettings.cs`): auto-load on; auto-assign auto-load on; `Backup_Saves` on; comprehensive backups off; check files on save on; automatic save on, every 300 s; autosave covers Map, Param, Text, Model, TimeAct but not Gparam and Material; scan for additions on, strict mode off; prefer loose files off. MCP: server off, port 22730, edits on, saving on, file access off.

Writes (`ConfigFiles.Write`): to `file.tmp`, then move over. An unreadable file is copied to `.bak`; if that fails the file is protected from writes for the session. `SaveChanged` runs every second, not while a field is being edited, and writes only when the text differs from what was last saved.

### 3.2 JSON dialect

All of these use System.Text.Json with `WriteIndented` (two spaces, the platform's newline), `IncludeFields`, enums as numbers, properties before fields. The default encoder escapes non-ASCII and `<`, `>`, `&`, `'`, `"`, `+`, `` ` `` as `\uXXXX` (upper-case hex). Alias and enum files use the relaxed encoder instead (no such escapes). Readers accept both, so byte equality is wanted for files users keep in version control (aliases, enums, `Release.json`) and only semantic equality for app data. Build one writer for both modes in `core-settings` and share it.

### 3.3 Themes

`Interface.json` and `Assets/Themes/*.json` (Amethyst, Ashen, Dark, Desert, Ember, High Contrast, Mesa, Midnight, Moss, Parchment, Purple) are the same flat map of about 110 colours: `"ImGui_...": {"X":r,"Y":g,"Z":b,"W":a}`, 0–1. `Interface_Selected_Theme` = "" means `Interface.json`; a missing theme falls back to it. Export writes the current colours to the theme folder and asks before overwriting. Files without `ImGui_Vanilla_Modified_Text` / `ImGui_Vanilla_Added_Text` get them from the older `ImGui_MapEditor_Vanilla*` or PrimaryChanged/AuxAdded colours. Several colours are obsolete and kept only so old themes load. On the web side publish every colour as a CSS custom property named after the member; the widget kit uses only those.

### 3.4 Localization

`Assets/Localization/Languages.json` = `{Languages:[{Key,Name,Folder,UICulture}]}`; folders `English` and `Chinese`. Every JSON file in a language's folder is `{Entries:[{Key,Text}]}`; the first entry of a key wins. Lookup: current language → English → the key itself. Arguments use .NET `string.Format` syntax (`{0}`, rarely `{0:N0}`, `{{`). The first launch picks the language by the UI culture or its parents. "Test Language" shows the keys. Reuse these files unchanged: serve the merged table to the web side once per language change and format there. Port UI text by key, never by copying English into components.

### 3.5 Keybinds

`Keybinds.json`: `{"Entries":{"<KeybindID>":[{"Key":<int>,"Ctrl":bool,"Shift":bool,"Alt":bool}]}}`; `Mousebinds.json` likewise. The key is the C# enum name (`MoveForward`, `MapEditor_Create_Map_Object`), the `Key` number is Veldrid's `Key` enum. Files are read entry by entry over the defaults, so an unknown or renamed action is skipped and logged, never fatal. About 167 defaults in 15 `InputCategory` groups; 12 mouse binds.

Matching rules (`InputManager.cs`): a modifier is required only when the binding sets it (extra modifiers don't block); an action may have several bindings; held repeat starts after 0.35 s then every 0.075 s; a release test ignores modifiers; `ExclusiveActions` / `BlockedActions` limit input in first-person mode; `InputManager` itself does not check whether a text field has focus: some editors test `WantTextInput`. The port does it centrally: while typing, no binding fires, with or without Ctrl or Alt, except Save and Toggle Tools (architecture.md §10). The port needs a table Veldrid `Key` ↔ `KeyboardEvent.code` in one place. Movement keys need held state, so send key-down and key-up to the viewport rather than "pressed" events. The retired `MapEditor_Cycle_Render_Type` stays in the enum; `ParamEditor_RowList_Jump_to_Row_ID` is hidden. Suppress the webview's own shortcuts (reload, find, zoom, back).

Focus: a shortcut applies to the window last focused. `Editors/Common/FocusManager.cs` holds one `EditorFocusContext` value (such as `ParamEditor_RowList`) and an optional owner for editors drawn twice. In the web UI, each panel declares its context as an attribute and the dispatcher reads it from the active element.

## 4. Projects

Sources: `Editors/Project Editor/` (`ProjectOrchestrator`, `ProjectEntry`, `ProjectEditorHandler`, `JSON/ProjectDescriptor.cs`, `Data/ProjectData.cs`), `Editors/Common/Data/CommonData.cs`.

### 4.1 Descriptor: `Projects/{GUID}.json`

| Member | Type, default | Note |
|---|---|---|
| `PinnedParams`, `PinnedRows`, `PinnedFields` | string[], {param: int[]}, {param: string[]} | Properties, so written first |
| `DirectMergeSources`, `DirectMergeOutputPath` | string[], "" | Param merger |
| `ProjectGUID`, `ProjectName`, `ProjectPath`, `DataPath` | | |
| `ProjectType` | int | DES 1, DS1 2, DS1R 3, DS2S 4, DS3 5, BB 6, SDT 7, ER 8, AC6 9, DS2 10, NR 15, DB_NT 16, DB 17; Undefined 0 |
| `ImportedParamRowNames`, `AutoSelect` | false | |
| `FolderTag` | "" | Sidebar group |
| `EnableExternalMaterialData` | true | |
| `EnableMapEditor`, `Model`, `Text`, `Param`, `Gparam`, `Material`, `EnableTextureViewer`, `EnableFileBrowser`, `Havok`, `Fx`, `Cutscene`, `Animation`, `Behavior`, `Emevd`, `Esd`, `Lua`, `Sound`, `TimeAct` | false | `Enable…Editor` |
| `EnableProjectileEditor`, `EnableFaceGenEditor` | true | True when absent, for older projects |

The type is fixed after creation. Keep unknown members when saving (the C# drops them; the port shares the folder with newer builds).

**Legacy**: `<project>/project.json` (`LegacyProjectDescriptor`: `ProjectName, GameRoot, GameType, PinnedParams, PinnedRows, PinnedFields, UseLooseParams, PartialParams, LastFmgLanguageUsed`) is written once on creation when absent, never updated. Import from such a file tries the dictionary form of the pins, then the list form, and turns on every editor.

### 4.2 The project folder

Game files sit at their game-relative paths. Smithbox's own data is under `<project>/.smithbox/`; every editor owns its part and the names must stay:

- `Assets/Aliases/<Type>.json`; `Assets/PARAM/<GAME>/...` (param metadata overrides, `Param Enums/<Key>.json`); `Assets/MSB/<GAME>`; `Assets/Scripts`
- `Project/Release.json`, `Project/Table Params.json`, `Project/Param Table Names/<lang>`, `Project/Map Object Names`, `Project/Asset Variants.json`, `Project/Scaleform Configuration.json`, `Project/Material/{Usage,Textures}.json`, `Project/HAVOK/{Aliases,Templates}`, `Project/FX/{Templates,Notes,References.json,Favorites.json}`, `Project/EMEVD/{Templates/<GAME>,Comments}`, `Project/ESD/Comments`
- `MSB/{Pinned Maps,Display Groups}.json`, `Workflow/...`, `port/<id>.json`, `Faces`, `Cutscenes`, `FileBrowserBookmarks.txt`

Also in the project folder: `.backup/`, `.recovery/`, and `<file>.bak` / `.prev` / `.temp` beside game files.

`<GAME>` is `ProjectUtils.GetGameDirectory`: DES, DS1, DS1R, DS2, DS2S, BB, DS3, SDT, ER, AC6, NR, DB_NT, DB. The dictionary file for Duskbloods' network test is spelled `DB-NT-File-Dictionary.json`.

### 4.3 Loading

Several projects can be open; one is selected and drives the editors. `LoadProject`: validate (type set, both folders exist) → semaphore (one load at a time) → phases with a progress popup: VFS 5 %, host 10 %, locator 20–35 %, data 40 %, editors 80 %. Data tasks run in parallel; one that fails is logged and its editor is unavailable, the rest continue. At start-up the first project with `AutoSelect` loads if auto-load is on. Failure shows a popup with the reason. `OodleSetup` copies `oo2core_*` from the game folder to the program folder before the first read.

Auxiliary projects: comparison and merge tools load a second project with only some data (`ProjectInitType`: ProjectDefined, MapEditorOnly, ParamEditorOnly, TextEditorOnly, MaterialEditorOnly, GparamEditorOnly, TimeActEditorOnly, EmevdEditorOnly, EsdEditorOnly). They are `IsAuxiliary` and never count as open.

Unload, reload and remove ask about unsaved changes, dispose the editors, then the VFS. Remove deletes only the descriptor.

## 5. Virtual file system

Sources: `src/Andre/Andre.IO/VFS/*.cs`, `Editors/Project Editor/ProjectVFS.cs`. `sb-containers` already has `BinderArchive`, `BhdDictionary`, BHD5, keys and decryption; the port adds the file systems over them.

Reading order of the merged `FS`:

1. `ProjectFS`: the project folder
2. `VanillaRealFS`: the game folder's loose files, only here if `Project_VFS_Prefer_Loose_Files` is on
3. `VanillaBinderFS`: the game's archives. Absent for DES, BB, DB_NT and DB, whose data is loose
4. `VanillaRealFS`

`VanillaFS` is archives then game folder, without the project; every "compare with vanilla" uses it.

- Paths are `/`-separated and usually start with `/`. The last component is a file only if it contains a dot (`VFSPath`). Archive lookups lower-case the path, then fall back to its hash.
- Archive names come from `Assets/UXM Dictionaries/<Name>Dictionary.txt`: DarkSouls, DarkSouls2 (DS2S), Scholar (DS2), DarkSouls3, Sekiro, EldenRing, EldenRingNightreign, ArmoredCore6. DS2 and DS2S look swapped; keep the mapping in `ProjectVFS`.
- `.bhd` / `.bhd5` pair with `.bdt`. An archive that fails to open is skipped and logged; the project still loads.
- Real file systems are case-sensitive on Linux. Add a case-insensitive lookup there in the project and game roots (a deliberate improvement; an exact match wins).
- Writes only ever go to `ProjectFS`. `RealVirtualFileSystem` has `RedirectWrites` (crash saves), `ReserveWrites` / `PendingWrite` (a reader of a file being saved waits for the writer), the `FileWritten` event and the `BeforeWrite` hook (game-read guard).
- Paths that would leave the root must be refused. The web side never gets a raw file path API; commands take project paths.

`ProjectFileStatus.cs`: whether a file is Added, Modified, Unchanged or None against vanilla. Computed in the background: bytes first, then DCX-decompressed content; revalidated after 5 s; a `Version` counter tells views to redraw.

## 6. File dictionaries and the locator

Sources: `Editors/Project Editor/ProjectFileLocator.cs` (1,008), `Utilities/ProjectFileLocatorMethods.cs`, `JSON/FileDictionary.cs`, `Application/GameProfile.cs`. Tests with goldens: `ProjectFileLocatorGoldenTests` (`Golden/ProjectFileLocator.golden.txt`), `GameProfileTests`, and `PathBuilderGoldenTests` for `Renderer/Locators/PathBuilder.cs`. Port against the golden files directly; no fixture generator is needed.

`Assets/File Dictionaries/<GAME>-File-Dictionary.json` = `{Entries:[{Archive,Path,Folder,Filename,Extension,Validated}]}`. Only `Validated` entries are used; the others are kept apart for the Sound Editor. `Filename` has no extension, `Extension` is that of `x.ext.dcx` without `.dcx`.

Then the project folder is scanned (setting `Project_Scan_Directory_For_Additions`): root files, folders starting with `.`, and `.bak`, `.prev`, `.temp` are skipped; strict mode adds only files in known folders. The merged list is sorted by `Filename` with .NET's culture comparison under the invariant culture, not ordinal. This order is visible in every file list, so port the comparer (ICU root collation) and pin it with the golden test.

`CompileDictionaries` fills about 40 lists by folder and extension (`MapFiles`, `ChrFiles`, `AssetFiles`, `PartFiles`, `TextureFiles`, `MapPieceFiles`, `CollisionFiles`, `Havok…Files`, `LightFiles`, `GparamFiles`, `EmevdFiles`...). Rules to keep:

- An archive whose name contains `sd` (the low-detail set) is excluded from most lists.
- DS1 unpacked installs: `.dcx` is stripped from an entry's path when only the plain file exists.
- DES drops an uncompressed twin when the `.dcx` exists.
- ER text files are ordered by folder, then base, `dlc01`, `dlc02`, then name.
- BB behaviors are `/chr/cNNNN.anibnd`; DB maps include `/asset/aep/mapstudio`.

`GameProfile` is a table by game: `FileDictionaryName`, `Ds2Layout`, `LowDetailArchives`, `LooseMapPieces`, `MapAreaFolders`, `MapCollision`, `Navmesh`, `AssetLayout`, `AssetsPerMap`. New per-game path questions go there, not into `match` arms in editors.

## 7. Aliases, enums and other shared metadata

`ProjectData` loads aliases from `Assets/Aliases/<GAME>/<Type>.json` and `<project>/.smithbox/Assets/Aliases/<Type>.json` (each source can be turned off). Format: an array of `{ID, Name, Description, Tags:[...]}` with ID as a string. Project entries win by ID. The merged list is sorted by the ID string (culture-sensitive `OrderBy`) on load, but by `AliasEntry.CompareTo` (natural number order, ignoring case) on save. Types: Assets, Characters, Cutscenes, EventFlags, Gparams, MapPieces, MapNames, Movies, Particles, Parts, Sounds, TalkScripts, TimeActs, Animations, Events, EsdFiles, EsdMachines.

Saving: one file per type, sorted, relaxed encoder, indented. The unsaved-changes save skips an empty list; the editor's Save writes it (`[]`), else deleted aliases would come back. "Save base" writes to a Smithbox source checkout and is for developers. The saved list is the merged one, so a project file can hold base entries too; keep that.

Enums are `ParamEnumEntry {Key, Names:[{Language,Text}], Options:[...]}` (`Editors/Param Editor/JSON/ParamEnums.cs`), one file per enum in `Assets/PARAM/<GAME>/Param Enums/<Key>.json`, project copy under `.smithbox/Assets/PARAM/<GAME>/Param Enums/`. Loading belongs to the Param area; only the menu is here.

`CommonData` (once per project): Havok class metadata from `Assets/HAVOK/<hkNNNN>/*.json`, Character Reloader offsets. `ScriptDocs`: hover text from `Assets/{ESD/Docs,HAVOK/Script Docs,LUA/Docs}/<GAME>.json` = `{Entries:[{Type,Kind,Receiver,Bank,Id,Name,Description,Params:[{Name,Format,Description,Optional}],Returns,Verified, ...extra}]}`.

`AliasHelper.cs` is the display side and is used by nearly every editor: names for characters, assets, parts, map pieces, maps, GPARAMs and texture containers; animation aliases (own character `c0000_a000_003000` → the character whose animations are shared → any character); names for map entities (an NPC's name through params and FMGs, treasure contents, player and system characters).

## 8. Edits and undo

Sources: `Editors/Common/{UndoStack,ActionManager,EditorAction,CompoundAction,EditState,UndoEditState,BackgroundSave,CacheBank}.cs`. Test: `UndoStackTests`.

Every edit is an `EditorAction` with `Execute()` and `Undo()` returning `ActionEvent` flags, an optional `DisplayName` (history list, undo label) and `Details` (tooltip). Each editor view has an `ActionManager`; the viewport editors use `ViewportActionManager` (viewport area) over the same `UndoStack<T>`.

`UndoStack` runs a change in this order, which handlers rely on: run the action → notify `IActionEventHandler`s → `Version += 1` → `ActionPerformed` → move the action between stacks → `AfterChange`. If the action throws, the stacks stay as they were but handlers are still notified, as it may have changed something. `IsRefused` returns a reason to refuse (logged). Other operations: `PushDone` (already applied, such as a drag), `UndoTo` / `RedoTo` (history list), `Retain` (drop actions of an unloaded map), `Take` / `Restore`. `CompoundAction` undoes the children already run when one fails. `PushSubManager` turns a child manager's work into one step (Mass Edit).

Rust: `trait Action<Doc> { fn apply(&mut self, &mut Doc) -> Result<Events>; fn undo(...) }`. Actions must refer to objects by stable id, not by reference or list index, as the C# holds object references. That is the biggest design difference: every document needs ids that survive reorder, delete and undo of a delete.

Dirty state: `EditState` (dirty flag and version; `BeginSave` notes the version, `ClearIfUnchanged` clears only if no edit came during the save) and `UndoEditState` (undoing back to the saved state is clean again; redo to it is not). Params have their own `ParamDirtyTracker`.

`CacheBank` caches computed lists until the next action. Not needed as such: the web side invalidates by `Version`.

Protocol for the web side: a mutating command returns the new document version and the changed ids; an event `doc-changed {editor, doc, version, events}` reaches every open view, MCP edits included. Sliders and drags send a preview and then one commit, so there is one undo step.

## 9. Saving

Source: `Editors/Project Editor/Utilities/ProjectUtils.cs` (`WriteWithBackup`, `WritePair`), `BackgroundSave.cs`.

`WriteWithBackup(project, path, file)`:

1. If `Project_Enable_Comprehensive_Backups` is on, copy the existing file to `<project>/.backup/yyyy-MM-dd_HH-mm-ss/<filename>` (a flat folder: two files of the same name in one second collide). Then serialise and compress with the DCX type the file was read with, unless the compression setting overrides it (`Editors/Param Editor/Enums/ParamSaveCompressionType.cs`). Regulations are encrypted with a zero IV for DS3, ER, NR and AC6 (`sb_containers::regulation`).
2. Run the game-read check (the `BeforeWrite` hook of the project file system, which gets the path and the final bytes). A fatal finding holds the save by throwing, so nothing is written.
3. Write `<file>.temp`.
4. If `Project_Enable_Backup_Saves` is on and the file exists, copy it to `<file>.prev`.
5. Move `.temp` over the file.
6. DES: when `X.dcx` is written and a plain `X` exists in the game or project, `ProjectVFS.MirrorDesDcxWrite` writes the decompressed `X` to the project too (DES reads the plain file).

A BHD/BDT pair is written with `WritePair`: `.tmp` files, old ones moved to `.old.tmp`, header first, rolled back if either move fails. `.bak` is only made when writing outside the project folder, with backups on, and when none exists (never overwritten: it is the vanilla copy). "Delete backup files" removes `.prev` and, if asked, `.bak`.

`BackgroundSave`: the model is serialised under the project's owner (0.1–0.6 s for a large map), then compressed and written by a worker (1.5–2.5 s). Files are reserved first, so any reader waits. One save at a time per editor. `EditorScreen.IsSavingUnsaved` reports it to the prompt and the rail.

**Unsaved changes**: each editor reports `GetUnsavedFiles()`; the project adds alias types, enums and the edited project form. `UnsavedChangesPrompt` serves Exit, Unload, Reload and Remove: if a save is running it waits, then lists what is left with Save all, Discard and Cancel. After Save all it waits for every worker, then checks again; anything left keeps the prompt open and says so.

**Autosave** (`ProjectEntry.Update`): every interval, only the editor in front, only if its include setting is on. Projectile counts as Param; FaceGen is excluded.

**Game-read guard** (`GameRead/GameReadGuard.cs`, `src/Andre/Andre.Formats/GameRead`, 8,343 lines): reads the bytes about to be saved the way the game's own parser does and reports what it would reject (Fatal), misread (Wrong) or ignore (Notice). Fatal holds the file until the user picks Save anyway or Don't save in the findings window. Skipped when the setting is off, during crash recovery and for paths outside the project.

## 10. Editors and links between them

`EditorRegistry.cs` lists the editors with id, name key, icon, category, availability and window id. Ids double as command endpoints: `file, map, model, material, texture, fx, hkx, tae, cutscene, animation, behavior, param, projectile, facegen, text, gparam, emevd, esd, lua, sound`, plus `project` and `settings`. `projectile` and `facegen` need the Param Editor. Tests: `EditorRegistryTests`, `EditorConditionsTests`.

`EditorScreen` is the contract each editor fulfils: name, endpoint, `Save`, `SaveAll`, `GetUnsavedFiles`, `SaveUnsaved`, `IsSavingUnsaved`, `OnGUI(commands)`, `OnDefocus` and viewport hooks.

**Command queue** (`EditorCommandQueue.cs`): a string `endpoint/verb/args`, split on `/`; one is taken per frame, the endpoint's editor is shown and gets the rest. A path inside an argument uses `|` for `/` (sound) or takes the remaining parts (`file/select`). The verbs in use:

| Endpoint | Commands |
|---|---|
| param | `select/<view\|new\|-1>/<param>/<row id>[/<field>]`, `view/<view>/<param>`, `search/<expr>`, `drawparam/...`, `menu/{ctrlVPopup, massEditRegex, massEditCSVExport/<n>, massEditCSVImport, massEditSingleCSVExport/<field>/<n>, massEditSingleCSVImport/<field>}` |
| map | `load/<map>`, `select/<map>/<name>[/<type>]`, `idselect/<kind>/<map>/<entity id>`, `sessionpreview/<map>/<variation>`, `placebase/...` |
| model | `load/<name>`, `select/...` |
| text | `select/<category>/<container>[/<fmg>/<id>]` |
| texture | `view/<container>/<texture>` |
| gparam | `view/<file>` |
| material | `select/<path>` |
| fx | `select/<id>` |
| tae | `select/...`, `addevent/...`, `retimemap/...`, `copyanim/...` |
| emevd, esd | `search/<value>`; `esd/select/<container>/<esd>` |
| sound | `find/<id>`, `select/<path with \|>`, `event/...` |
| behavior, animation, facegen, projectile | `select/...`, `register/...`, `open/...` |
| file | `select/<path>` |

Keep the string form (MCP `select_*` tools and Soapstone produce it) and parse it into a typed Rust enum at one point. `-1` means the active view, `new` a new view.

Field-level links (`Editors/Common/Decorators/`): param rows, FX ids, sound ids, ESD talk ids and project enums. Each gives resolved names under a value, a "Go to" context entry, Ctrl+click and a picker. They are the glue between areas: define one backend trait `resolve(kind, value, context) -> [Reference {label, command}]`, with each editor's area registering its resolver.

## 11. Differences per game

`EditorConditions.cs` decides availability (tested):

| Editor or feature | Games |
|---|---|
| Time Act | all but DS2, DS2S |
| GPARAM | all but DES, DS1, DS1R |
| FX Editor | DES, DS1, DS1R, DS2, DS2S, BB, DS3, SDT, ER, AC6, NR (playback: DS3, SDT, ER, AC6, NR) |
| Cutscene | DS3, SDT, ER, AC6, NR |
| Projectile | all but DB, DB_NT |
| FaceGen | DES, DS1, DS1R, BB, DS3, SDT, ER, NR |
| Behavior | AC6 (`.bhv`) and the games with Havok behaviors |
| Sound | FMOD for DS1 to SDT, Wwise for ER, NR, AC6, DB_NT; not DES, DB |
| EMEVD | all but DES, DB |
| ESD | all but DB |
| Lua | DES, DS1R, BB, DS3, SDT, ER, NR, AC6, DB_NT |
| Havok | all but DS2 |
| Animation | by Havok SDK (5.x, 2014, 2015, 2016, 2018, 2019) |
| Loose data, no archives | DES, BB, DB_NT, DB |
| ME3 launch | DS3, SDT, ER, AC6, NR |

DS2 and DS2S keep everything in `/model/...` binders (`Ds2Layout`). Entity ids: `EntityID` in most games, `Common_EntityID` on NR and DB_NT regions, `EntityData.EntityID` on their parts (`MsbEntityIds.cs`).

**ME3** (`Utilities/ModEngineHandler.cs`): writes `<profile folder>/<safe name>-<GUID>.me3`, CRLF, exactly (trailing spaces included):

```
profileVersion = "v1"
natives = []

[[packages]] 
id = "{name}" 
source = "{path}" 

[[supports]]
game = "{er|ac6|ds3|sdt|nr}"
```

and runs `me3 launch --profile <file>`. The executable is searched in the setting, PATH and `%LocalAppData%\Programs\garyttierney\me3\bin`.

**Steam** (`Utilities/SteamUtils.cs`): library folders from the registry (`WOW6432Node\Valve\Steam`) or the usual Linux and macOS folders, then `libraryfolders.vdf` and the app manifests. App ids: DS1 211420 (in `DATA`), DS1R 570940, DS2 236430, DS2S 335300, DS3 374320, SDT 814380, ER 1245620, AC6 1888160, NR 2622380.

## 12. Traps

- Shared app data: the C# program and the port run on the same files. Never write a format the C# can't read, never drop unknown keys, never renumber enums.
- Culture-sensitive sorting in file lists; `StringComparer.OrdinalIgnoreCase` elsewhere. Check each sort.
- `float` text: use shortest round-trip, as .NET does (`sb-params/src/dotnet.rs` has helpers).
- A project save must never leave a half-written file: temp and rename, on the same volume.
- Windows names: `Editors/Common/Utils/FilePathUtils.cs` holds the rules for names typed by users.
- 556 MB of `Assets` are data, reused as they are; ship them as Tauri resources and read them from the resource folder, not through the webview.
- UI rule from CLAUDE.md: a text field commits when it is left (blur, Enter, Tab), Escape reverts, and pressing Cancel must not commit the field it blurs. A dialog with several inputs applies only with Apply. Build it into the kit's text field once.
