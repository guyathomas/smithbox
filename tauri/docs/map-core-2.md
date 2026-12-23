# Core map, part 2: features, services and work packages

Continues `map-core.md`. Paths are under `src/Smithbox.Program/` unless they start with `src/`.

## 13. Features by window

### 13.1 Main window (`Smithbox.cs`, `Interface/EditorRail.cs`, `Editors/Common/EditorStub.cs`)

- Menu bar: Preferences and Shortcuts (both open the Settings Editor), Help (wiki, GitHub), the log lines, running-task status.
- Editor rail on the left: one button per editor, icon or text (`Interface_Editor_Rail_Text_Labels`), icon scale 0.5–3, colour per editor, reorder with Ctrl+drag (`Interface_Editor_Rail_Order`; editors missing from the saved order go last), category separators only in the default order, an unsaved mark (refreshed once a second), a loading state.
- Editor host: shows one editor at a time; docks inside each editor are the user's and are kept between runs (ImGui's ini). Editors that aren't shown keep their state. The port stores its own layout file, not `imgui.ini`.
- A failing editor shows a fault panel (Retry, copy, open crash logs) instead of ending the program (`EditorFaults.cs`). In the web UI this is an error boundary per editor plus an error result per command.
- Popups: project loading progress, load failure, unsaved changes, renderer warning.

### 13.2 Log (`Logger/`)

`TaskLogs.Publish(LogEvent)` fans out to subscriptions. Two `LoggerUI` instances: actions and warnings. Each shows its last line in the menu bar with a colour fade, and hides it after the fade time from the settings. The arrow opens a window with every line, Clear and Copy to clipboard. Messages have a level, a priority (Low, Normal, High; default by level) and a category (type name). MCP keeps its own ring (`McpLog`). In Rust: a `tracing` layer feeding a ring buffer and an event to the web side.

`Application/Utils/TaskManager.cs`: named live tasks with a requeue rule (none, wait then requeue, repeat), a completed and a failed message. Shown by the developer Task Viewer; Soapstone waits for them all after a param reload. Users: param reload, param comparison, param validation, break data. Replace with a small registry over tokio.

### 13.3 Project Editor (`Editors/Project Editor/`)

- **Sidebar** (`GUI/ProjectSidebar.cs`): New, Import (a legacy `project.json`), filter; the Open group, then a group per game in `ProjectTypeOrder` (DES, DS1, DS1R, DS2, DS2S, BB, DS3, SDT, ER, NR, AC6, DB_NT, DB), then by `FolderTag`, names sorted ignoring case. Collapsed groups are kept in `Interface_Project_List_Collapsed_Groups` (`open`, `game_ER`). Double-click loads or switches. Context menu: Load, Switch, Reload, Unload, Copy GUID.
- **Start page** (`ProjectScreen.cs`): create a project for a detected Steam game or any game; "load last" when nothing is open. File menu: open the project storage folder.
- **Create** (`ProjectCreateView`, `ProjectConfigureMenu`): four steps (game, data folder with Steam detection, project folder with New folder, name), advanced options (editor toggles, group tag). Errors block creation: no type, no or missing folder, no name. Warnings don't: project inside the game folder, folder used by another project, game executable missing (table `GameExecutables`).
- **Overview**: name, paths and load state; Load, Switch, Unload, Reload; editors to enable; settings; ME3 (create profile, launch); maintenance (delete `.prev` and `.bak` files, delete `.backup`); remove from the list. Changes apply with Update, which reloads a loaded project (after the unsaved-changes prompt); Revert drops them.
- **Tabs**: Overview, Tools (Project Merge, needs params), Release, Aliases, Enums. The last three explain what is missing when the project isn't loaded.
- **Release** (`Release/ProjectReleaseBuilder.cs`, `GUI/ProjectReleaseView.cs`): scans the project, lists included and left-out files with reasons and sizes, writes a ZIP (to `<zip>.partial`, then moved). Settings in `.smithbox/Project/Release.json`: `{OutputFolder, ArchiveName, RootFolder, ExcludePatterns[]}`. Rules, first match wins: dot names; `.bak .prev .temp .tmp .old .backup .partial`; `.zip .7z .rar`; `Thumbs.db desktop.ini .log`; WitchyBND or Yabber folders (`_witchy-*.xml`, or a folder named like a sibling with dots as dashes, at most three); text copies (`x.fmg.xml`, or `X.js` beside `X`); root `project.json`; user patterns (`*`, `**`, `?`, trailing `/` for folders only, `#` comments, no slash = any level, ignoring case). The scan is pure logic: test it on a temporary tree.
- **Aliases** (`Metadata/GUI/ProjectAliasMenu.cs`): type list, table with ID, name and tags; add, duplicate, delete, multi-select, undo and redo, "undo all", filter, sources (base, project), copy as text or table with delimiter `Project_Alias_Export_Delimiter` (`;`), regenerate, Save to project or base.
- **Enums** (`ProjectEnumMenu.cs`): the same for param enums: options with key, name and description per annotation language.
- **Game-read findings** (`GameRead/GameReadWindow.cs`): file, problem, effect and severity; held saves with Save anyway / Don't save; notes toggle.

### 13.4 Settings Editor (`Editors/Settings Editor/`, `Preferences/`, `Keybinds/GUI/`)

Three panes: Help, Preferences, Shortcuts. File menu: save or revert preferences and shortcuts; Developer menu when `Developer_Enable_Tools` is on.

`PreferenceItem` = order, category (tab), section, title and description keys, spacer, inline name, allowed games, draw function. Tabs: System, Project, Interface, Viewport, Map, Model, Param, Text, GPARAM, Material, Texture, Time Act (the Model and Material definitions are empty). About 230 items; editor tabs show only when the editor is loaded; a search filters titles and descriptions. In the port, make the definitions data (setting key, kind, range, options, games) rendered by one component. Special items: language, theme choice and theme builder, fonts, rail order and colours, MCP status and tool groups, ME3 path, reset buttons for viewport groups.

Shortcuts (`KeybindsMenu.cs`): groups by category, search, several bindings per action, "press a key" capture, clear, revert one or all, keyboard and mouse parts. The C# does not warn about two actions on one key.

### 13.5 File Browser (`Editors/File Browser/`)

- **File List**: tree of every file the locator knows (`Framework/FileTree.cs`, built in the background, rebuilt on reload or Refresh). Colours: replaced by the project, project only. Search syntax (§13.6) plus `ext:flver,tpf` and `path:/chr/c2`; project files only; breadcrumb; bookmarks (`.smithbox/FileBrowserBookmarks.txt`, one path per line, folders end in `/`); Ctrl/Shift multi-select. Actions: open in editor, copy to project, show in Explorer, export, copy name or path, bookmark.
- **Item Viewer**: path, where the file comes from, size, format, compression, entry count; the entries of a binder as a tree (BND3/4, BXF3/4, TPF, nested binders; `Utils/FileContainerReader.cs` takes the version from the file's magic, not the game). An entry's key joins names with `|`. Preview: texture thumbnail, text (first 64 KB) or hex dump (first 4 KB); nothing over 32 MB is read.
- **Tools**: exporter (container, entries, unpacked to `c0000-chrbnd-dcx/`, textures as DDS, PNG and others, whole folders; options: decompress, keep container path, overwrite), unpacker (writes the archives to a folder with at most 6 workers, selective by top folder, never overwrites, lists what it wrote in `.smithbox_unpack_manifest.txt`; Delete removes only listed files), binder search (nested to depth 3, 2,000 results).
- Several views side by side. Command `file/select/<path>`.

### 13.6 Shared widgets (`Interface/`, `Editors/Common/`)

- **Filter syntax** (`EditorFilters.cs`): `|` separates alternatives, `+` joins terms that must all match, `!` negates, `modified` / `added` match the vanilla state where the list has one. Terms are trimmed, ignore case and match the text, its alias or a secondary text by containing it, or by equality with Exact; some lists also split the text on `_` and the alias on spaces. The map list uses `SearchFilters.IsMapSearchMatch` instead: `|` only, map id parts, tags, and `600000` read as `60_00_00`.
- **Tools window** (`ToolSections.cs`): tools register under a category; a list beside the tool, or a combo when narrow; filter; collapsed categories; tabbed tools. 140 files use it.
- **Header bar** (`EditorQuickBar.cs`): cog menu, search, icon buttons. **Vanilla markers** (`VanillaMarkers.cs`): colours and tooltip, rolled up to parents, off with `Interface_Vanilla_Highlight`. **Aliases** beside names, wrapped or cut. **Help button**, **empty state**, **explained button** (a disabled button says why), keybind hint in a tooltip, multi-button row, colour headers (`GUI.cs`).
- **Icons**: Fork Awesome glyphs. Use the same font so names map one to one.
- **Code editor** (`Interface/CodeEditor/`), used by Lua, HKS, EMEVD, ESD and FMG text: line numbers, multiple cursors, find and replace with regex, block folding, bracket match, Lua and HTML-like highlighting, completion after two letters or `:`/`.`, hover documents, problem markers with messages, jump, toggle comment. It commits when left, and Escape never reverts. Replace it with CodeMirror 6; port only the languages, completion, hover and marker providers. `CodeTextInput` is the small text-box form. Text keeps its CRLF or LF.

### 13.7 Shared editor parts (`Editors/Common/`)

- **Entity model**: `Entity` wraps one object (MSB part, region, event, light; model bone, mesh, dummy) with children, references, transform, visibility and render proxy. It reads fields by name through reflection (`GetPropertyValue("Position")`), collects references from attributes, and creates property-change and transform actions. Rust has no reflection: the MSB and FLVER areas must expose a field table (name, kind, getter, setter, reference kind, rotation order). That table also drives the property grids, MCP and Soapstone. Agree on it first.
- **`MsbEntity`**: chooses the model, collision, proxy or shape for each MSB type and game, model masks from the NPC param, grass, walls, edges, fog, light shapes and shadow flags. Renderer-bound.
- **Character composition** (`CharacterComposition.cs`, `FaceComposition.cs`): the part models that make up a character or NPC from its params (equipment slots, body parts hidden by masks, face parts by number range per game). Used by 45 files.
- **Previews**: animation preview panel (poses only in the renderer, worn models follow), model thumbnail grid, asset browser.
- **Camera clips** (`Camera Clips/CameraClip.cs`): one JSON per clip in `<program folder>/.smithbox/Camera Clips/<game>/`: `Name, Game, MapId, Created, CaptureRate, FovDegrees, Aspect, SmoothedSeconds, Samples[]`. Move new clips to the app data folder if the program folder isn't writable, and read both.

## 14. The running game (Windows only)

`Memory/GameLink.cs` holds one connection per project, one lock and a busy flag, shared by the FMG, material, GPARAM, FX and world reloaders and the event flag tool. Offsets are data: `Assets/Game Link/<GAME>/<version>.json` (AC6, DS1R, DS2, DS2S, DS3, ER, NR, SDT), an array of groups by `exeVersion`; the group of the running version is tried first, then newest first. Addresses come from byte patterns (`"48 8B ?? ..."`) with a `"0x3/0x7"` rel32 spec. Actions: quit to title (sets a request byte and withdraws it if unread), Reload World (`WorldReload.cs`: ER and NR save first, AC6 loads the last save; slot method), heap scan, remote thread. Safety rules in the comments (withdraw requests, never free memory a timed-out thread may use) must be ported.

`Tools/Character Reloader/`: reloads a character in DS3, SDT, ER, NR, AC6 from `Assets/Character Reloader/<GAME>/*.json`, by a call or a list node, optionally when its files change on disk (chrbnd, anibnd, behbnd, texbnd, script).

`EventFlags/`: for ER, whether a flag's block exists (`ErEventFlagAllocation`: the project's four allocation lists plus `Assets/EVENTFLAG/ER/Tile Table.json`), shown wherever a flag is edited. The monitor watches changes in ER, NR, AC6, DS3 and SDT and sets flags after one confirmation per session.

Rust: the `windows` crate behind `cfg(windows)`; other systems report the feature as absent, as `PlatformFeatures.GameMemory` does. The pattern scanner, offset resolver and flag layout are plain code testable on byte arrays.

## 15. Servers

**MCP** (`Utilities/MCP`, 17,157 lines; `src/Smithbox.Mcp`): Streamable HTTP on `http://127.0.0.1:<port>/mcp`, loopback only. `Smithbox.Mcp` bridges stdio to it (`--port`, `--url`). 21 tool groups set to Auto, On or Off (`Mcp_Tool_Groups`), plus core tools that are always there; connected clients are told when the list changes. Tool names, argument names and JSON results are a public contract: port them exactly. Permission checks: edits, saving, file access. Calls run on the project's owner with a timeout; long ones poll each frame and report progress. Image tools return PNG and keep named captures for `compare_captures`. Resources: `smithbox://params/{param}`, `smithbox://reference/mass-edit`, `smithbox://emevd/instructions`, `smithbox://esd/{kind}`, `smithbox://timeacts/events`. Tool messages are English on purpose.

Capture mode: `--mcp-capture <GAME> --game-data <file> [--mcp-port] [--mcp-root] [--mcp-idle-minutes] [--mcp-allow-file-access]`: a temporary vanilla project, port 22731, edits on, saving never, no settings written, closes after 30 idle minutes or on `shutdown`. Useful as the port's own end-to-end harness: run the same tool calls on both programs and compare the JSON.

Rust: `rmcp` or a small axum handler. Each editor area registers its tools; the host only provides the registry, permissions and dispatch.

**Soapstone** (`src/Andre/SoapstoneLib`, `Utilities/SoapstoneService.cs`): gRPC for DSMapStudio-compatible tools, port 22720, three `.proto` files, 15 calls (server info, objects, search, open resource/object/search, mass edit, param read/write/reload). Use tonic with the same protos. The C# client half (`SoapstoneClient`, `KnownServer`) isn't needed by Smithbox.

## 16. Dead code and things the platform replaces

| C# | Why |
|---|---|
| `Application/FeatureFlags.cs`, `Memory/RequestFileReload.cs`, `Editors/Common/ReflectionHelper.cs`, `Project Editor/JSON/{ProjectEnums,FormatInformation}.cs`, `src/Andre/Andre.IO/{Asset,Locator}`, `src/Andre/Andre.Core/AndreLogging.cs` | No users |
| `src/Andre/Andre.Core/Containers/StridedByteArray.cs` | Already in `sb-params` |
| `Application/LibraryFolder.cs`, `src/Smithbox.ReleaseLayout`, `src/Smithbox.OpenGL`, `Enums/RenderingBackend.cs` | .NET library loading, OpenGL fallback |
| `Interface/{TextShaper,DPI,DockLayout,ImPlotHelper}.cs`, `InterfaceUtils` UTF-8 helpers, `EditorFaults` ImGui recovery | The browser does it. Check Arabic and Chinese text once |
| `CodeText`, `CodeDocument`, `CodeUndoStack`, `CodeEditorState`, `CodeEditorWidget*`, `CodeFolding`, `CodeBrackets`, `CodeSearch` | CodeMirror |
| `Logger/QueuedTaskScheduler.cs`, `TaskManager` | tokio |
| `Memory/FreeListAllocator.cs` | GPU buffer allocator: renderer area |
| `Editors/Common/CacheBank.cs` | Replaced by document versions |
| `*JsonSerializerContext.cs`, `EditorTableUtils.cs` | serde, widget kit |

## 17. Work packages

Contents, notes and checks of each package are here. Where dependencies, order or crates differ, `packages.tsv` and
`architecture.md` §14 are right.

"After" names packages of other areas in words, since their ids are in the other maps.

| Id | C# | Lines | Depends on | After / notes |
|---|---|---|---|---|
| core-vfs | `src/Andre/Andre.IO/VFS`, `Andre.Core/Game.cs`, `Project Editor/ProjectVFS.cs` | 1,910 | sb-containers | First |
| core-settings | `Application/{CFG,ConfigFiles,Startup}.cs`, `Settings/*`, `Interface/{UI,Localization}.cs`, `Keybinds/{Keybinds,Mousebinds,InputCategory,InputManager}.cs`, `Utilities/AppDataFolder.cs`, resource enums | 6,250 | none | First. Includes the .NET JSON writer |
| core-project-model | `Project Editor/{ProjectFileLocator.cs,JSON,Data,Enums,Utilities/{ProjectFileLocatorMethods,SteamUtils,ModEngineHandler}.cs}`, `Application/GameProfile.cs`, `Common/{EditorConditions.cs,Data,Utils/FilePathUtils.cs}`, lookups in `AliasHelper.cs`, `Renderer/Locators/PathBuilder.cs` | 4,270 | core-vfs, core-settings | Golden tests exist |
| core-save-undo | `Common/{UndoStack,ActionManager,EditorAction,CompoundAction,EditState,UndoEditState,BackgroundSave,IActionEventHandler,CacheBank}.cs`, `Common/Enums/{ActionEvent,VanillaStatus}.cs`, `ProjectUtils.cs`, `ProjectFileStatus.cs`, `CrashRecovery.cs` | 1,800 | core-vfs, core-settings, core-project-model | Small, but everything builds on its API |
| core-app-host | `Smithbox.cs`, `ProjectOrchestrator.cs`, `ProjectEntry.cs`, `ProjectEditorHandler.cs`, `Common/{EditorRegistry,EditorScreen,EditorStub,EditorFaults,EditorCommandQueue,IEditorView}.cs`, `Logger/*` (not GUI), `TaskManager.cs`, `Platforms`, `PlatformUtils`, `OodleSetup`, `LoadTrace`, `CrashLogFile`, `src/Smithbox.Vulkan/Program.cs` | 6,350 | the four above | Tauri 3 host, owner task, command bus, events |
| core-ui-kit | `Interface/{GUI,Icons,InterfaceUtils,VanillaMarkers,FilterStrings,DPI,DockLayout,TextShaper,ImPlotHelper}.cs`, `Common/{EditorFilters,ToolSections,EditorQuickBar,EditorTableUtils,FocusManager}.cs`, `Utils/SearchFilters.cs` | 4,980 | core-settings | Web components; can start against mock data |
| core-shell-ui | `EditorRail.cs`, `Logger/GUI`, `UnsavedChangesPrompt.cs`, the popups and menus of `Smithbox.cs` and the orchestrator | 1,150 | core-app-host, core-ui-kit | First window that runs |
| core-project-ui | `ProjectScreen.cs`, `Project Editor/GUI/*`, `Release/*` | 3,720 | core-shell-ui, core-save-undo | |
| core-metadata-ui | `Project Editor/Metadata/*` | 2,620 | core-shell-ui, core-save-undo | Enums tab after the param metadata loader |
| core-preferences-ui | `Preferences/*`, `Settings Editor/*`, `Keybinds/GUI/*` | 9,200 | core-shell-ui | Repetitive |
| core-code-editor | `Interface/CodeEditor/*` | 5,900 | core-ui-kit | CodeMirror 6 |
| core-file-browser | `Editors/File Browser/*` | 5,500 | core-shell-ui, core-save-undo, sb-assets | Texture previews after the texture decoder |
| core-reference-helpers | `Common/Decorators/*` | 1,120 | core-app-host, core-ui-kit | Resolver registry now; param, FX, sound and ESD resolvers after those areas |
| core-game-read-formats | `src/Andre/Andre.Formats/GameRead/*` except Havok and navmesh, `Project Editor/GameRead/*` | 5,130 | core-save-undo, core-ui-kit, sb-containers | |
| core-game-read-havok | `GameRead/{Hkx*,Anibnd*,Navmesh*,OldNavmesh*,Cutscene*}.cs` | 3,670 | core-game-read-formats, sb-havok | |
| core-entity-base | `Common/Entity/{Entity,EntityHelper,ModelEntity,PlacementEntity,TimeActModelEntity}.cs`, `Common/Universe`, `Utils/{PropFinderUtil,MsbEntityIds}.cs`, the two remaining enums | 4,050 | core-save-undo, sb-assets | After MSB formats; with the viewport's selection and transform API |
| core-entity-msb | `Common/Entity/{MsbEntity,DrawableHelper}.cs`, entity names in `AliasHelper.cs` | 2,390 | core-entity-base, core-composition | After the renderer's scene and proxies; params and text |
| core-composition | `Common/Utils/{CharacterComposition,FaceComposition,ModelFileChoices}.cs` | 1,430 | core-project-model, sb-params, sb-assets | After the param bank |
| core-preview-tools | `Common/Tools/{AnimationPreviewPanel,ModelPreviewBrowser,AssetBrowserTool}.cs`, `Common/Camera Clips` | 1,410 | core-shell-ui, core-composition | After the renderer and Havok animation |
| core-game-link | `Memory/*` (not FreeListAllocator, RequestFileReload), `Common/Tools/Character Reloader`, `Common/JSON` | 3,640 | core-app-host, core-ui-kit | Windows |
| core-event-flags | `Common/EventFlags/*` | 2,250 | core-game-link, core-project-model | Allocation part needs no game |
| core-mcp-host | `Utilities/MCP/*.cs`, `Tools/{Project,Log,Check,Vanilla,File,Search}Tools.cs`, `src/Smithbox.Mcp` | 4,910 | core-app-host, core-save-undo | Check, Vanilla and Search grow with each editor |
| core-mcp-tools-data | `Tools/{Param,Text,Gparam,Material,Structure.Data,TextureAsset,Render,FaceGen,Sound,Projectile}` | 3,400 | core-mcp-host | After those editors' backends |
| core-mcp-tools-scripts | `Tools/{Emevd,Esd,Lua,TimeAct,Behavior,BehaviorEdit,BehaviorTemplate,Bhv,Havok,Structure.Scripts,Animation,Cutscene,Fx}` | 6,690 | core-mcp-host | Same |
| core-mcp-tools-scene | `Tools/{Map,Model,Capture,EditorCapture}` | 2,430 | core-mcp-host, core-entity-msb | After the viewport's image capture |
| core-soapstone | `src/Andre/SoapstoneLib`, `Utilities/SoapstoneService.cs` | 7,080 | core-app-host | After params, text, maps. 2,645 lines are an FMG table |
| core-updater-release | `Updater/*`, `src/Smithbox.Updater`, `src/Smithbox.ReleaseLayout` | 885 | core-app-host, core-ui-kit | Packaging, version check |

Order: core-vfs + core-settings + core-ui-kit → core-project-model → core-save-undo → core-app-host → core-shell-ui → everything else in parallel.

Updater facts: checks `https://api.github.com/repos/vawser/Smithbox/releases/latest`, compares `tag_name` (leading `v` removed) with the program version, downloads the first `.zip` asset, checks its `sha256:` digest, extracts over a folder the user picks (path traversal refused). Tauri's updater needs signed artifacts and an update manifest; until the maintainers set that up, keep this flow. A release of the port must not replace a C# install in place: the asset choice "first zip" would mix them, so name and pick assets explicitly.

## 18. File coverage

Every folder of the scope maps to a package or §16: `Application` → settings, project-model, save-undo, app-host; `Interface` → ui-kit, code-editor, settings, shell-ui; `Preferences` → preferences-ui; `Keybinds` → settings, preferences-ui; `Logger` → app-host, shell-ui; `Updater`, `src/Smithbox.Updater`, `src/Smithbox.ReleaseLayout` → updater-release; `Platforms` → app-host; `Memory` → game-link; `Smithbox.cs` → app-host, shell-ui; `Editors/Common` → save-undo, app-host, ui-kit, reference-helpers, entity-base, entity-msb, composition, preview-tools, game-link, event-flags, project-model; `Editors/Project Editor` → project-model, save-undo, app-host, project-ui, metadata-ui, game-read-formats, shell-ui; `Editors/Settings Editor` → preferences-ui; `Editors/File Browser` → file-browser; `src/Andre/Andre.IO`, `Andre.Core` → vfs; `src/Smithbox.Mcp`, `Utilities/MCP` → mcp packages; `SoapstoneLib` → soapstone.

Outside the scope, claimed here because nothing works without them: `src/Andre/Andre.Formats/GameRead`, `Utilities/{AppDataFolder,CrashLogFile,OodleSetup,PlatformUtils,LoadTrace,SoapstoneService}.cs`, `Renderer/Locators/PathBuilder.cs`, `src/Smithbox.Vulkan/Program.cs`. If another map claims one, this map gives way.

Not claimed by this map and needing an owner: `Developer/` (5,388 lines, developer tools), `Port/` (8,445, map porting between games), `Formats/` (907), `Utilities/{Utils,ConcurrentSortedDictionary,SoulsMapMetadataGenerator}.cs` and the folders `Utilities/{Character,Fbx,Havok,Interchange}`.
