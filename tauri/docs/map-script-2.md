# Text and scripting editors: port brief (2 of 2): packages

Features, rules and file formats: [map-script.md](map-script.md).

## 12. Ground rules for every package

- **Backend first, without UI.** Put models, edits, search, merge, compare and text conversion in crates with no Tauri types. The MCP tools
  (`core-mcp-tools-data`, `core-mcp-tools-scripts`) and the Full Mod merge call the same functions.
- **Parity.** Most of the logic has no ImGui dependency, so a generator in `tauri/parity/Generators/<Name>.cs` can link the C# file with `<Compile Include>`
  and write inputs and outputs as fixtures. Files under `Framework/`, `Data/` that do use ImGui: every `*ViewHandler`, `EsdCatalog`, `TimeActPlayback`, `TimeActRumblePlayback`,
  `TimeActViewportFilters`, `TimeActSoundPlayback`, `TimeActEditorShortcuts`, `TimeActContainerWrapper`, `TextViewSelection`, `TextShortcuts`, `LuaScriptCommands`, `CutsceneSubtitles`,
  `CutsceneFades`, `CutsceneSoundPlayback`, `GparamSelection`, `GparamShortcuts`. Code that needs a `ProjectEntry` follows `src/Smithbox.Tests/TestProjects.cs`, which sets one up without the UI.
- There are no game files in the repository. Synthetic fixtures (built by the C# writers) prove the logic; `src/Smithbox.Tests/GameData/ScriptAndMaterialSaveTests.cs` shows how to
  check against a real install where one is configured. UI packages can only be checked by hand by the user.
- Ordering, tie-breaking and text formatting must match: `OrderBy` is stable, floats print as C# `R` in the invariant culture, `OrdinalIgnoreCase` compares upper-cased.
- Every UI package needs core-app-host, core-ui-kit, core-save-undo; every backend package core-vfs, core-project-model, core-save-undo. They aren't repeated in the table.

## 13. Packages

Contents, notes and checks of each package are here. Where dependencies, order or crates differ, `packages.tsv` and
`architecture.md` §14 are right.

Lines are C# lines (counted with a script). Layer, difficulty and priority as in the workflow's schema. Paths are relative to the editor's folder.

### Shared by several editors

| Id | Files | Lines | Layer, difficulty, priority | Depends on |
|---|---|---|---|---|
| script-code-editor | `Interface/CodeEditor/*`, as one web component over CodeMirror 6 with the contract in §10 | 6,498 | ui, medium, core | core-ui-kit |
| script-mqb-format | `src/Andre/SoulsFormats/SoulsFormats/Formats/MQB/*` | 1,259 | format, medium, common | sb-io |
| script-esd-dlse-edd | `src/Andre/.../Formats/ESDDLSE/*`, `EDD.cs`; ESD `Framework/{EsdDlseConvert,EsdBinderEntries}.cs` | 1,557 | format, hard, common | sb-scripts, sb-containers |

**Claimed twice.** `script-code-editor` is the same work as `core-code-editor`; `script-mqb-format` and the formats in `script-esd-dlse-edd` are also listed in `havok-fmt-misc`. Do each once: keep the ids here,
and leave `havok-fmt-misc` with the ASTC decoder and Switch 2 header.

### Text

| Id | Files | Lines | Layer, difficulty, priority | Depends on |
|---|---|---|---|---|
| script-text-core | `Actions/`, `Data/`, `Enums/`, `JSON/`, `Utils/`, `Framework/{TextDifferenceManager,TextEntryGroupManager}.cs`, `Tools/TextFinder.cs` | 6,950 | backend, medium, core | sb-scripts, sb-containers |
| script-text-ui | screen, the rest of `Framework/`, `GUI/`, `Tools/{TextUndoHistory,TextEntryCreatorTool}.cs` (`RtlTextInput`, 1,381, becomes a browser text field) | 7,998 | full-stack, medium, core | script-text-core, script-code-editor |
| script-text-tools | `Tools/{FmgDumper,FmgExporter,FmgImporter,GlobalTextReplacement,GlobalTextSearch,TextCoverageReport,TextDataTransferTool,TextImportPlan,TextLanguageSyncTool,TextStoredExportList}.cs` | 3,453 | full-stack, medium, common | script-text-ui |
| script-text-merge | `Tools/TextMerge.cs`, **plus the shared merge panel**: source picker, item tree, choices, conflict modes, filters, Apply, stale check (§1) | 1,580 | full-stack, medium, common | script-text-tools |
| script-text-reloader | `Tools/{FmgReloader,FmgReloaderTool,FmgReloadSource}.cs` | 1,238 | full-stack, hard, niche | script-text-ui, core-game-link |

`TextCategorization.cs` (2,212) is mostly tables: generate Rust tables, don't retype them. Its `BloodMessageFmgName_DS2`, `CommonFmgName_DS2`, `TalkFmgName_DS2` and `Item_MsgBndID_DB` are unused.

### EMEVD

| Id | Files | Lines | Layer, difficulty, priority | Depends on |
|---|---|---|---|---|
| script-emevd-core | `Data/`, `Actions/`, `Framework/{EmevdChecks,EmevdCompare,EmevdEventOps,EmevdInline,EmevdMassEdit,EmevdScript,EmevdStructure,EmevdStructureEdit,EmevdValueRoles}.cs` | 4,574 | backend, hard, core | sb-scripts, sb-containers (regulation) |
| script-emevd-ui | screen, `Framework/{EmevdSelection,EmevdViewHandler}.cs`, `GUI/` but the code view | 5,607 | full-stack, hard, core | script-emevd-core, script-text-core |
| script-emevd-code-tools | `Framework/{EmevdCode,EmevdCode.Read,EmevdTemplates,EmevdTemplateFill}.cs`, `GUI/{EmevdCodeView,EmevdCodeLanguage}.cs`, `Tools/*.cs` | 4,865 | full-stack, hard, common | script-emevd-ui, script-code-editor, core-event-flags |
| script-emevd-merge | `Tools/Merge/` | 3,891 | full-stack, hard, common | script-emevd-code-tools, script-text-merge |

### ESD

| Id | Files | Lines | Layer, difficulty, priority | Depends on |
|---|---|---|---|---|
| script-esd-core | `Actions/`, `Data/`, `Framework/{EsdChecks,EsdCompare,EsdEdits,EsdExpr,EsdExprText,EsdLayout,EsdRoles,EsdSearch,EsdStructure,EsdStructureEdit}.cs` | 5,061 | backend, hard, core | script-esd-dlse-edd, sb-scripts |
| script-esd-ui | screen, `Framework/EsdViewHandler.cs`, `GUI/` but the code view, `Tools/{EsdCalledByTool,EsdPaletteTool,EsdSearchTool}.cs` | 6,724 | full-stack, hard, core | script-esd-core, script-text-core, core-event-flags |
| script-esd-code | `Framework/{EsdScript,EsdHoverDocs}.cs`, `GUI/{EsdCodeView,EsdScriptLanguage}.cs` | 2,160 | full-stack, hard, common | script-esd-ui, script-code-editor |
| script-esd-merge | `Tools/Merge/` | 3,869 | full-stack, hard, common | script-esd-ui, script-text-merge |

### Time Act

| Id | Files | Lines | Layer, difficulty, priority | Depends on |
|---|---|---|---|---|
| script-tae-data | `Data/` but `{TimeActContainer,TimeActModelWrapper}.cs`, `Enums/`, `JSON/`, `Framework/{TimeActEventGroups,TimeActSaveCheck,TimeActReverseLinks,TimeActBehaviorRegistration,TimeActDuplicateAnimationFiles,TimeActCopiedAnimation}.cs` | 4,181 | backend, hard, core | sb-scripts, sb-containers |
| script-tae-edit | `Framework/{TimeActAction,TimeActAnimationActions,TimeActEntryActions,TimeActEventActions,TimeActMassEditActions,TimeActRevert,TimeActRevertActions,TimeActHistory,TimeActCommandQueue,TimeActEventFilter,TimeActSelection}.cs`, `Tools/Query/`, `Tools/MassEdit/` but the tool | 5,003 | backend, medium, core | script-tae-data |
| script-tae-ui-lists | screen, `GUI/{TimeActEditorView,TimeActSourceWindow,TimeActSelectionWindow,TimeActAnimationSelectionWindow,TimeActToolWindow,TimeActVanillaDisplay}.cs`, `Framework/TimeActEditor{Shortcuts,ViewHandler}.cs`, `Tools/{TimeActSearchTool,TimeActHistoryTool,TimeActFiltersTool}.cs` | 4,571 | full-stack, medium, core | script-tae-edit |
| script-tae-ui-timeline | `GUI/{TimeActGraphWindow,TimeActPropertiesWindow}.cs` | 4,279 | full-stack, hard, core | script-tae-ui-lists |
| script-tae-massedit-ui | `Tools/MassEdit/TimeActMassEditTool*.cs` | 3,295 | ui, medium, common | script-tae-ui-lists |
| script-tae-merge | `Tools/Merge/` (clips included) | 4,009 | full-stack, hard, common | script-tae-ui-lists, script-text-merge |
| script-tae-playback | `TimeActUniverse.cs`, `Data/{TimeActContainer,TimeActModelWrapper}.cs`, `GUI/TimeActViewportWindow.cs`, `Framework/{TimeActPlayback,TimeActEventDisplay,TimeActEventResolver,TimeActSimulation,TimeActBehaviorLayers,TimeActRootMotionDisplay,TimeActMaskDisplay,TimeActOpacityDisplay,TimeActWeaponDisplay,TimeActViewportFilters}.cs` | 4,929 | renderer, hard, core | script-tae-ui-timeline, renderer-animation, renderer-viewport-ui, renderer-debug-primitives, havok-anim-codec, core-composition, param-bank |
| script-tae-effects-combo | `Framework/{TimeActEffectPlayback,TimeActFloorEffects,TimeActMagicDisplay,TimeActRumblePlayback,TimeActSoundPlayback,TimeActComboBake}.cs`, `Tools/{TimeActComboBuilderTool,TimeActComboBuilderTool.Bake,TimeActSimulationTool}.cs` | 3,467 | renderer, hard, common | script-tae-playback, visual-fx-viewport, visual-projectile-sim, script-sound-backend, havok-anim-clip |

The timeline is a canvas component. `havok-anim-timeline-ui` and the Cutscene timeline need the same base (time axis, zoom, playhead, bar drag): agree on one before starting.

### Lua

| Id | Files | Lines | Layer, difficulty, priority | Depends on |
|---|---|---|---|---|
| script-lua50-compiler | `src/DSLuaDecompiler/LuaCompiler/`: Lua 5.0.2 parser and dumper, built from its C source with `cc` or ported | 187 (plus Lua itself) | format, medium, common | sb-io |
| script-luadec-core | `src/DSLuaDecompiler/LuaDecompilerCore/`: `IR/`, `CFG/`, `Analyzers/`, `Utilities/` but `ArraySet.cs`, the root files but `DotGraphPrinter.cs` | 9,072 | format, hard, core | sb-io |
| script-luadec-passes | `LanguageDecompilers/Lua50Decompiler.cs`, the live files of `Passes/` | 4,076 | format, hard, core | script-luadec-core, script-lua50-compiler |
| script-luadec-hks | `LanguageDecompilers/HksDecompiler.cs`, `Passes/{CleanupHavokInstructionsPass,MergeMultipleBoolAssignmentPass}.cs`; for `havok-behavior-scripts` | 1,463 | format, hard, common | script-luadec-passes |
| script-lua-lang | `Framework/{LuaLexer,LuaParser,LuaSyntax,LuaNames,LuaDecompile,LuaCompile,LuaScriptStructure,LuaReferences}.cs` | 2,122 | backend, medium, core | script-luadec-passes, script-lua50-compiler |
| script-lua-editor | screen, `Data/`, `Framework/{LuaScriptCommands,LuaDefinitionIndex,LuaCompletionSource,LuaHoverDocs,LuaAiMethods}.cs`, `GUI/{LuaFileList,LuaScriptView,LuaToolWindow}.cs`, `Tools/{LuaGlobalSearch,LuaOutline}.cs` | 4,215 | full-stack, medium, core | script-lua-lang, script-code-editor, sb-scripts |
| script-lua-sim | `Framework/{LuaBattleGoal,LuaSituation,LuaInterrupts,LuaNpc,LuaSimulation}.cs` | 2,968 | backend, hard, common | script-lua-lang, param-bank |
| script-lua-viewport | `Framework/{LuaTimeAct,LuaTargetGizmo}.cs`, `GUI/{LuaActPlayer,LuaViewer,LuaViewportControls}.cs`, `Tools/{LuaBattleView,LuaViewportFiltersTool}.cs`, `Tools/First Person/` | 5,102 | renderer, hard, common | script-lua-editor, script-lua-sim, script-tae-effects-combo |

- `script-luadec-core` is large but 972 lines are `BinaryReaderEx` (use sb-io) and 1,053 are `BitSetArray`, `Interval`, `JaggedArray` (use std types). C# nodes are classes shared by reference: use an arena with ids.
  Dictionary and set iteration order can leak into the output, so check each one that is iterated.
- Decompiler fixtures need bytecode, and `lua502.dll` runs only on Windows x64. Compile small Lua sources with `script-lua50-compiler`, decompile them with the C# (which runs on Linux), and compare text for text. HKS has no compiler here:
  its fixtures must come from game files, so it stays unproven until someone supplies them.
- Lua fixtures with the C# compiler can only be made on Windows. Until then compare the Rust compiler's output through the C# decompiler, and check the dump header against the DLL's once.

### Graphics params

| Id | Files | Lines | Layer, difficulty, priority | Depends on |
|---|---|---|---|---|
| script-gparam-core | `Actions/`, `Data/`, `Enums/`, `JSON/` but the reloader's, `Utils/` | 3,901 | backend, medium, core | sb-scripts, sb-containers |
| script-gparam-ui | screen, `Framework/` but `GparamMapEnvironment.cs`, `GUI/` but the viewport | 5,082 | full-stack, medium, core | script-gparam-core |
| script-gparam-search-massedit | `Tools/Search/`, `Tools/MassEdit/` | 4,516 | full-stack, medium, common | script-gparam-ui |
| script-gparam-transfer | `Tools/Transfer/`, `Tools/{GparamDataTransferTool,GparamJSON}.cs` | 2,238 | full-stack, medium, common | script-gparam-ui |
| script-gparam-merge | `Tools/Merge/` | 3,400 | full-stack, hard, common | script-gparam-transfer, script-text-merge |
| script-gparam-viewport | `GparamUniverse.cs`, `Framework/GparamMapEnvironment.cs`, `GUI/GparamViewportWindow.cs`, `Tools/GparamViewportPreviewTool.cs` | 1,524 | renderer, hard, common | script-gparam-ui, map-scene, map-lighting, renderer-viewport-ui |
| script-gparam-reloader | `Tools/Memory/`, `JSON/GparamReloaderOffsets.cs` | 1,774 | full-stack, hard, niche | script-gparam-ui, core-game-link |

### Cutscene

| Id | Files | Lines | Layer, difficulty, priority | Depends on |
|---|---|---|---|---|
| script-cutscene-core | `Data/`, `Framework/{CutsceneEdits,CutsceneStructureEdits,CutsceneStarter,CutsceneLength,CutscenePlacementEdit,CutscenePlayerPlacement,CutsceneCameraKeys,CutsceneCameraEdit,CutsceneCameraClipImport,CutsceneActorBuilder,CutsceneActorEdits,CutsceneResourceTypes,CutsceneCast,CutsceneTalk}.cs` | 4,890 | backend, hard, common | script-mqb-format, sb-havok, havok-anim-codec, sb-containers |
| script-cutscene-ui | screen, `Framework/CutsceneViewHandler.cs`, `GUI/` but the viewport, `Tools/` | 6,029 | full-stack, hard, common | script-cutscene-core, script-text-core, map-session |
| script-cutscene-viewport | the rest of `Framework/`, `CutsceneUniverse.cs`, `GUI/CutsceneViewport*.cs` | 4,897 | renderer, hard, common | script-cutscene-ui, renderer-animation, renderer-viewport-ui, renderer-gizmos-grids, map-scene, core-composition, visual-fx-viewport, script-sound-backend |

### Sound

| Id | Files | Lines | Layer, difficulty, priority | Depends on |
|---|---|---|---|---|
| script-sound-formats | `Formats/` (FEV, FSB, BNK, HIRC, WEM, sound banks info, name rules) | 1,734 | format, medium, common | sb-io |
| script-sound-backend | `Data/`, `Actions/`, `Playback/` | 3,043 | backend, medium, common | script-sound-formats, sb-containers |
| script-sound-ui | screen, `Framework/`, `GUI/`, `Tools/` | 2,483 | full-stack, easy, common | script-sound-backend |

`Formats/`, `VgmstreamCli.cs` and `SoundNameRules.cs` are free of Smithbox dependencies, so fixtures are easy. For playback use one Rust audio output (for example `cpal`) and keep the clock in the backend, as the Time Act and Cutscene viewports sync to it.

## 14. Order

1. script-code-editor, script-text-core, script-emevd-core, script-esd-dlse-edd then script-esd-core, script-tae-data then script-tae-edit, script-gparam-core, script-mqb-format, script-sound-formats then script-sound-backend,
   script-luadec-core and script-lua50-compiler. All independent of each other.
2. The `-ui` packages of each editor, script-luadec-passes, script-lua-lang, script-lua-sim, script-cutscene-core.
3. Tools and code views; script-text-merge, then the other merges.
4. Viewports once `renderer-viewport-ui` and `renderer-animation` exist: script-tae-playback, script-tae-effects-combo, script-cutscene-viewport, script-gparam-viewport, script-lua-viewport.

## 15. Files other areas own

Settings structs (`Application/Settings/*`: core-settings) and pages (`Preferences/Definitions/*`: core-preferences-ui); `Common/Decorators/{SoundReferenceHelper,EsdReferenceHelper}.cs` (core-reference-helpers; script-sound-backend and script-esd-core register the
lookups); `Common/EventFlags` (core-event-flags); `Renderer/Animation/SibcamData.cs` (renderer-animation-data, used by the rumble preview); FX merge (visual-fx-merge); MCP tools (core-mcp-tools-*).

## 16. Dead code: no port (1,995 lines)

- `Text Editor/Enums/{FmgJson,FmgJsonSerializerContext}.cs`; `Time Act Editor/Framework/TimeActPropertyCache.cs`; `Gparam Editor/Actions/BatchChangeAction.cs`, `Enums/{EditEffectType,GparamEditorContext}.cs`.
- DSLuaDecompiler: `Lua53Decompiler.cs` (Smash games), `Annotations/ESDFunctions.cs`, `DotGraphPrinter.cs`, `Utilities/ArraySet.cs`, and the passes AnnotateEnvActFunctions (its call is commented out), DetectGenericListInitializers,
  both DetectUnassignedLocals (class names swapped between the two files), DropSsaNaive, EliminateRedundantAssignments and ResolveClosureUpValues53 (Lua 5.3 only), PeepholeOptimization, FixBrokenLoops.
- Unreachable while sound replacement is off: most of `Sound Editor/Data/SoundImport.cs` and `Formats/WemWriter.cs`.
- `Assets/EMEVD/Names/*.tsv` is input for a developer tool, not the program.

## 17. Depends on Windows, native code or a running game

| Part | In C# | In Rust |
|---|---|---|
| FMG and GPARAM reloaders, Event Flags | Read and write the game's memory through `Memory/GameLink.cs`, remote calls and byte patterns from `Assets/` | core-game-link; Windows only, hidden elsewhere |
| Compile on Save | `lua502.dll`, Windows x64 | Build Lua 5.0.2 in; works everywhere |
| Sound decoding | `vgmstream-cli.exe` child process, shipped for Windows only | Same process as a Tauri sidecar per system; without it only lists and names work |
| Sound output | SDL2 | A Rust audio crate |
| Oodle for Kraken files | Native library | Already handled by `sb-containers::oodle` |
| Playback views | Veldrid Vulkan viewport | The renderer area |

## 18. Coverage

A script matched the packages above plus §16 against every `.cs` file of the eight editors, `Interface/CodeEditor` and `src/DSLuaDecompiler`: each file is in exactly one package or listed as dead.
Not surveyed by running anything: no C# or Rust was built and no game file opened, so per-game behaviour comes from the code and its comments.
