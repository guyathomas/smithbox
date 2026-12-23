# Param Editor port map (1 of 2): features, model, packages

Brief for porting `src/Smithbox.Program/Editors/Param Editor` (184 files, 65,206 lines) and `src/Smithbox.Data/Assets/PARAM` to Rust and a web UI.
Part 2, [map-param-2.md](map-param-2.md), holds the compatibility contract: load and save per game, paths, JSON and XML formats, the mass edit language, CSV and delta formats. Read the sections your package names there.

Paths below are relative to `src/Smithbox.Program/Editors/Param Editor/` unless they start with another folder. `P` = the project folder, `A` = the app's `Assets`, `D` = `AppDataFolder.Root`.
The C# behaviour is the reference. Known C# bugs are listed in part 2 §9: port the intent, not the bug, and keep reading files the bug wrote.

Method note: this is a source survey. No C# was run. Items marked (unchecked) were seen in names or comments only.

## 1. What already exists in Rust

`sb-params`: PARAM, PARAMDEF, PARAMTDF; typed cells with bitfields, `Param::apply_paramdef`, `expand_row_size`, `insert_row`, `set_row_order`, `copy_row`, `rows_equal`, and .NET number formatting (`dotnet.rs`: `format_f32`, `format_f64`). `CellParam` is the other (SoulsFormats cell) model.
`sb-containers`: BND3/4, BXF, DCX, regulation encryption, Oodle loading. `sb-scripts`: FMG, GPARAM, EMEVD, ESD, TAE. `sb-assets`: MATBIN.
Not there: `StructParam` (`src/Smithbox.Program/Formats/StructParam.cs`, "stay params", DS3: one struct, no rows). `param-bank` adds it, probably to `sb-params`. Nothing about projects, VFS, undo, META or UI exists yet; those shared parts are in §7.

## 2. Data model

| C# | Role | Port advice |
|---|---|---|
| `Data/ParamData.cs` | Per project: paramdefs, META, annotations, enums and all other JSON; the banks; background diff worker | One `ParamData` in the backend, behind the project handle |
| `Data/ParamBank.cs` | Name → `Param` for one source. Primary (project), Vanilla (game), any number of Aux (other projects) | Holds the load and save per game |
| `Param` / `Param.Row` / `Param.Column` | Rows are objects. **Selection, undo actions, diff caches, clipboard and the merge code hold row references and compare by identity** | Give each row a stable uid for its lifetime; keep order as a list of uids. Undoing a delete must bring back the same uid. Never address a row by index or by ID across an edit: IDs repeat |
| Row key across files | `(ID, occurrence)`: the n-th row with that ID. Used by names, CSV, vanilla reset, deltas, reloader | See part 2 §6 for the 0-ID quirk of position keys |
| Table params | Params in `Table Params.json`: rows sharing an ID form one group; compared, merged and exported as whole groups (`Framework/ParamRowGroups.cs`) | |
| Pseudo columns | ID and Name act as columns beside the real ones (`ParamUtils.GetCol/Get/GetAs`) | |

**Diffs.** Per bank, sets of rows that differ: primary against vanilla, vanilla against primary, aux against primary, aux against vanilla. A row is modified when no row with the same ID in the other bank has the same bytes (`ParamBank.ComputeParamDiff`; names are ignored). A worker recomputes only params marked stale; the UI reads the last finished set. In Rust: compute off the UI path, push "diff changed for param X" to the web side.

**Dirty tracking** (`Framework/ParamDirtyTracker.cs`). Each param has an edit version. A save snapshots the versions, and after success cleans only params whose version has not moved, so edits made during a save stay dirty. A failed save keeps everything dirty.

**Editing and undo.** Every edit is an `EditorAction` run by the editor's `ActionManager` (`Editors/Common`):

| Action (`Actions/`) | Does |
|---|---|
| `PropertiesChangedAction` | Sets fields, names or IDs of rows, with before and after |
| `AddParamsAction` | Inserts clones. Redo re-inserts the *same* clones. Finds a free ID by offset, adds a `_1` style name suffix, can replace rows of the same ID, can offset the row's own references (Attack, Bullet, Behavior, SpEffect, Source) for a deep duplicate; -1 is no reference |
| `DeleteParamsAction` | Removes rows, remembers positions, selects the next row |
| `ReorderRowAction` | Drag or Alt+Up/Down |
| `ResetParamToVanillaAction` | Whole param back to vanilla, matched by ID and occurrence |
| `AddRowsToTableGroup`, `TableGroupNamesChangedAction` | Table params; the second only changes the name JSON, so it does not dirty the param |
| `AddGeneratedRowsAction` | Weapon generator rows, plus text entries |
| `ParamDeltaImportAction` | Snapshot of the touched params for a delta import |

Rules to keep: the execution guard blocks actions that change the row list while a save runs, but lets field edits through; mass edit pushes a sub-manager so its many actions become one entry; undo to any point (`UndoTo`), undo all with a confirm; an unchanged value adds no entry. Row name import is not undoable: it marks the params dirty.

**Field input.** Text applies when the field is left (Enter, Tab, click), and Escape cancels. Integer fields refuse non-integers with a red outline. A bitfield's range is 0 to 2^bits - 1. A whole number outside the range is refused too, unless `ParamEditor_Field_Input_Clamp_Out_Of_Range` is on, which sets the nearest limit. A pasted `f123` (an FXR name) reads as 123. In the web UI: commit on `blur` and `change`, cancel on Escape, never lose a pending edit when the row changes under the field; send the row uid with the commit, not "the current row".

**Selection** (`Framework/ParamSelection.cs`). Per param: active row, multi-selection, compare row and field, row search, field search. A 6-deep history serves Back. State lives per view. Several views can be open (`ParamViewHandler`); a closed one leaves an empty slot so `view/<index>` commands stay valid.

**Saving.** Part 2 §1. In short: only dirty params, only binders that hold one, written with backup, row names optionally stripped into JSON first. The AC6 design binder saves with the params.

## 3. Cross-editor links

Incoming, as command strings on `EditorCommandQueue`, parsed by `Framework/ParamCommandQueue.cs`:
`param/select|view/<viewIndex|-1|new>/<Param>/<RowID>[/addOnly | /<field>]`, `param/back`, `param/search/<text>`, `param/menu/ctrlVPopup`, `param/menu/massEditRegex[/text]`, `param/menu/massEditCSVExport/<AllRows|ModifiedRows|SelectedRows or 0-2>`, `param/menu/massEditCSVImport`, `param/menu/massEditSingleCSVExport/<field>/<type>`, `param/menu/massEditSingleCSVImport/<field>`, `param/menu/distributionPopup/<field>`.

Outgoing: `text/select/<category>/<file>/<fmg>/<id>`; `map/load`, `map/select`, `map/idselect/enemy`, `map/placebase`, `map/sessionpreview`; `model/load/<id>/Asset`; `projectile/select/<Param>/<ID>`; the FaceGen row command.

About 45 files in other editors read `ParamData` directly (Text, Map, FaceGen, Projectile, MCP tools, Soapstone, Lua, EMEVD, ESD, FX, TAE, Havok, Model, icons). Keep a small, stable read API in `param-bank`: get param, row by ID, cell by field name, rows by ID, META and annotation lookup, vanilla status (`Utils/ParamVanillaStatus.cs`), plus "run this as an undoable param edit" for FaceGen, Projectile and MCP.

## 4. Features and where they are

**Layout.** `ParamEditorScreen` (menus, save entry points, popups, first-open prompt to import row names), `GUI/ParamEditorView` (one view: list panes and tool window), `Framework/ParamViewHandler`, `Framework/ParamShortcuts` (all key actions), `GUI/ParamToolMenu` (Tools window and menu).

**Params pane** (`GUI/ParamListWindow`): search, categories (`Tools/ParamListCategories`, with an editor that writes to the project), pins first, community names, stay params, SDT far model params, sort, modified and added colours, context menu (pin, copy name, reset to vanilla, export raw `.param` to `P/param`).

**Table pane** (`GUI/ParamTableWindow`, table params only): groups by ID with names, search in groups or rows, summed chances and counts, duplicate, delete, change ID, name a group, save and load group names.

**Rows pane** (`GUI/ParamRowWindow`): search (lenient mass edit syntax) with modified filter, pins, multi-select, reorder, row grouping by consecutive ID, FMG title beside the name (`Framework/ParamRowDecorators`), blue for added and green for modified, compare against a row, context menu: rename, change ID, duplicate, delete, reverse lookup (`Tools/ParamRowTools`), name from or to linked rows (`Tools/ParamRowNameManipulationTool`), generate name, jump to Projectile or FaceGen. Row operations are in `Tools/ParamRowOperations`, `ParamRowDuplicate`, `ParamRowDelete`, `ParamSortTool`; clipboard in `Framework/ParamClipboard`; paste options (ID offset, auto ID, replace, after selection) in `GUI/ParamPasteMenu`; go to row in `GUI/ParamFindMenu`.

**Fields pane** (`GUI/ParamFieldWindow`, input in `GUI/ParamFieldInput`, headers in `GUI/ParamFieldSections`, stay params in `GUI/StayParamFieldWindow`): columns for project, vanilla, each aux bank and the compare row; name mode (community, source, both), layouts with groups and chance totals, pins, padding, offsets, tooltips, per-field reset, value distribution (`GUI/ParamStatisticsMenu`), and per-field help from META. `Framework/ParamFieldDecorators` draws under and beside a value, each with label, hint, click and context menu: enum, project enum, aliases (particle, sound, flag, cutscene, movie, character), tile (NR), virtual reference, external file reference, FMG and map FMG reference, param reference, group reference (DS2), icon preview, colour picker, CalcCorrect and SoulCost graph with CSV export, param field offset. Links to maps and models from bonfires, return points, areas, grass, assets, buddy stones, bullets and item lots: `Framework/ParamMapReferences`, with one item lot version per game.

**Tools window:**

| Tool | Files | Notes |
|---|---|---|
| Edit History | `Tools/ParamEditHistoryTool` | List, jump to any point |
| Data Finders | `Tools/Finders/*` | Field name, field value, row ID, row name, ID set, value set |
| Mass Edit | `Mass Edit/*` | Commands with preview, autofill and quick commands; structured find and edit; scripts. Also a popup (`MassEditPopupMenu`) |
| Modified Filter | `Tools/ParamModifiedFilter` | Rules that hide known modified rows |
| Comparison | `Tools/ParamComparisonTool` | Load aux projects, report, row compare, field compare |
| Row Names | `Tools/ParamRowNameTool`, `RowNameHelper`, `Tools/Row Name Generator/*` | Import, export, edit, generate |
| Weapon Generator | `Tools/Weapon Generator/*` | Learns infusion rules from the param, makes infused weapons with their text |
| AC Assembly (AC6) | `Tools/AC Assembly/*` | Edits design files, undoable, saved with params |
| Data Transfer | `Tools/Data Transfer/*`, `Tools/ParamIO` | CSV in and out: clipboard, file, folder of files, single field, names |
| Upgrader (ER, AC6, NR) | `Tools/ParamUpgrader`, `Tools/Upgrader/*` | One version step at a time, conflict list, makes step diffs |
| Merge | `Tools/Merge/*`, `Tools/ParamMerger` | Regulations and projects; delta patches; full mod folders (shown in the *Project* editor's tool window) |
| Delta Patches | `Tools/Delta Patcher/*` | Export and import `.json` patches with preview trees |
| Map Pattern, Map Placement, Random Appear (NR) | `Tools/MapPattern*`, `MapPlacementPanel`, `PlacementUsersList`, `RandomAppearPanel` | Shown by field presence, not by game type |
| Categories, Pin Groups | `Tools/ParamListCategories`, `ParamPinGroups` | |
| Param Reloader, Give to Player | `Tools/Memory/*` | Write to the running game |
| Event Flags | `Editors/Common/EventFlags` | Shared tool, another area |

Shortcuts: copy, paste, duplicate, delete, select all, find, jump to row, undo, redo, save, sort rows, view and apply mass edit, CSV import, CSV export (all, modified, selected, names, param, picker), reload selected or all, toggle tools.

**Settings:** 140 keys under `CFG.Current.ParamEditor`, defined in `Application/Settings/ParamEditorSettings.cs` with UI in `Preferences/Definitions/ParamEditorPrefs.cs`. Key names and defaults must stay, since `Configuration.json` is shared.

**Text:** keys `PARAM_*` in `src/Smithbox.Data/Assets/Localization/English/Param-Editor-*.json`. Reuse the files as they are.

## 5. Hard parts

1. **`dynamic` and `object`.** Mass edit, references and CSV pass boxed values and rely on .NET conversion, rounding and `ToString`. Use `sb_params::Value` and one conversion module with fixtures; do not re-invent it per tool.
2. **Row identity** (§2). Decide it once, in `param-bank`.
3. **Regex.** Commands take .NET regular expressions with a 250 ms limit. `fancy-regex` covers look-around and back-references; it has no wall clock limit, so set its backtrack limit. Differences (balancing groups, some class syntax) go in an error message, not a silent mismatch.
4. **Volume.** ER ships 179 paramdefs and some params are very long. Rows and fields must be virtualised and fetched by range; diffs, decorators and search stay in the backend.
5. **Merges.** Upgrade, delta merge and full mod merge are three different engines. Port each with its tests; do not unify them.
6. **Field window.** Its decorators call into Text, Map, Model, icon and alias services. Define provider traits, and show the plain value when a provider is absent.

## 6. No port

| Item | Why |
|---|---|
| `Tools/ParamDebugTools.cs` (331) | Developer menus that write bundled data into a source checkout or dump lists. The C# app stays available for this. Its `PickSmithboxRepo` is used by other developer tools |
| `ParamUtils.HasDeveloperRowNames` (no such folder exists), `ParamRowOperations.CopyRowDetails`, `ParamPinGroups.SetAutoGroupName`, `ParamTableWindow.UpdateTableGroupIDs` and `GetChanceFieldName`, `ParamClipboard.HasClipboardContents`, `ParamSelection.RemoveRowFromSelection` and `CleanAllSelectionState`, `SearchEngine.addExistsFilter`, `RowNameAnimationIndex.HasTimeAct`, `SoulsMemoryHandler.RelativeOffset`, `ParamData.CopyMetadataFile`, `ParamLocator.GetParamdefForParam` and `GetMassEditScriptCommonDir` | The name occurs only at its definition |
| `Enums/ParamRowNameImportType`, `Enums/ParamRowTrimType` | Unused types |
| `Tools/ParamMerger.cs` (38) | Thin wrapper; its call goes in the merge UI |
| `JSON/ParamEditorJsonSerializerContext.cs` | Source generator plumbing; serde replaces it. Its options matter: part 2 §3 |
| ImGui table, id and popup plumbing in all `GUI/` files; `Tdfs/` for DES, SDT, ER | No reader in the C#. The AC6 `Tdfs` *are* read, by the Behavior Editor |

## 7. Needed from outside this area

The shared architecture is in [map-core.md](map-core.md) (settings, projects, VFS, undo §8, saving §9, links §10). `param-` packages assume these parts exist, and should code against a trait until they do:
project and VFS (`TargetFS`, `VanillaFS`, write with backup), configuration store, localisation, undo stack with guard and sub-managers, navigation bus (the command strings of §3), background tasks with progress, alias and project enum lookup, FMG lookup by role (Text area), icon and texture preview, map queries (Map area: load, select, entity search, `NrPlacementIndex`, `NrAttachPointLocator`), process memory (Windows).

## 8. Packages

Contents, notes and checks of each package are here. Where dependencies, order or crates differ, `packages.tsv` and
`architecture.md` §14 are right.

Lines are C# lines. Every package needs the shared parts of §7 that its files use. "Fixtures" means a new generator in `tauri/parity/Generators`, run against the C#. `parity` references only the format libraries today; `Smithbox.Tests` already references `Smithbox.Program`, so follow its `TestProjects.cs` and `ParamBankSaveTests.cs` for setup of a project without the UI.

Order: assets → bank → edit-core → (search-engine, references) → ui-shell-lists → everything else in parallel. The backend half of each tool package needs only `param-edit-core`, so it can start before the shell exists.

| Id | Files | Lines | Layer, difficulty, priority | Depends on |
|---|---|---|---|---|
| `param-settings` | `Application/Settings/ParamEditorSettings.cs`, `Preferences/Definitions/ParamEditorPrefs.cs` | 2,274 | ui, easy, common | configuration store |
| `param-assets` | `Data/ParamData.cs` (loaders), `JSON/*`, `META/*`, `Enums/*`, `Renderer/Locators/ParamLocator.cs`, `Assets/PARAM` | 3,900 | backend, medium, core | sb-params |
| `param-bank` | `Data/ParamBank.cs`, `Formats/StructParam.cs`, `Data/ParamData.cs` (setup order, diff worker), `Framework/ParamDirtyTracker.cs`, `Tools/RowNameHelper.cs` (strip and restore), `Utils/ParamUtils.cs` (touched checks, `RowMatches`, versions), `Utils/ParamVanillaStatus.cs` | 4,300 | backend, hard, core | param-assets, sb-containers |
| `param-edit-core` | `Actions/*` (not `ParamDeltaImportAction`), `Framework/ParamSelection.cs`, `ParamClipboard.cs`, `ParamCommandQueue.cs`, `ParamRowGroups.cs`, `Tools/ParamRowOperations.cs`, `ParamRowDuplicate.cs`, `ParamRowDelete.cs`, `ParamSortTool.cs`, `Utils/ParamUtils.cs` (values, columns, graphs), `ParamFieldUtils.cs`, `ParamEditorScreen.cs` | 5,600 | backend, medium, core | param-bank |
| `param-search-engine` | `Mass Edit/Search Engine/*` | 1,691 | backend, hard, core | param-edit-core |
| `param-mass-edit-engine` | `Mass Edit/Edit Engine/*`, `MassEdit.cs`, `MassEditState.cs`, `MassEditTemplate.cs` | 2,245 | backend, hard, common | param-search-engine |
| `param-references` | `Utils/ParamReferenceResolver.cs`, `ParamFmgUtils.cs`, `Framework/ParamRowDecorators.cs`, `ParamFieldDecorators.cs`, `Tools/ParamRowTools.cs` | 3,255 | full-stack, hard, core | param-edit-core |
| `param-ui-shell-lists` | `GUI/ParamEditorView.cs`, `ParamListWindow.cs`, `ParamRowWindow.cs`, `ParamFindMenu.cs`, `ParamPasteMenu.cs`, `ParamStatisticsMenu.cs`, `ParamToolMenu.cs`, `Framework/ParamViewHandler.cs`, `ParamShortcuts.cs`, `Utils/ParamEditorHints.cs`, `Tools/ParamListCategories.cs`, `ParamPinGroups.cs`, `ParamEditHistoryTool.cs` | 5,556 | ui, hard, core | param-edit-core, param-search-engine |
| `param-ui-fields` | `GUI/ParamFieldWindow.cs`, `ParamFieldInput.cs`, `ParamFieldSections.cs`, `StayParamFieldWindow.cs` | 2,733 | ui, hard, core | param-ui-shell-lists, param-references |
| `param-ui-tables` | `GUI/ParamTableWindow.cs` | 1,610 | full-stack, medium, common | param-ui-shell-lists |
| `param-ui-mass-edit` | `Mass Edit/Autofill Engine/*`, `MassEditPopupMenu.cs`, `MassEditToolMenu.cs`, `MassEditUtils.cs`, `Mass Edit/Structured/*` | 3,874 | full-stack, medium, common | param-mass-edit-engine, param-ui-shell-lists |
| `param-finders-compare` | `Tools/Finders/*`, `Tools/ParamModifiedFilter.cs`, `ParamComparisonTool.cs` | 3,464 | full-stack, medium, common | param-search-engine, param-ui-shell-lists |
| `param-data-transfer` | `Tools/ParamIO.cs`, `RowNameHelper.cs` (import, export), `Tools/Data Transfer/*`, `ParamRowNameTool.cs`, `ParamRowNameManipulationTool.cs` | 3,975 | full-stack, medium, common | param-edit-core, param-ui-shell-lists |
| `param-delta-patcher` | `Tools/Delta Patcher/*`, `Actions/ParamDeltaImportAction.cs` | 2,209 | full-stack, medium, common | param-edit-core, param-ui-shell-lists |
| `param-upgrader` | `Tools/ParamUpgrader.cs`, `Tools/Upgrader/*` | 2,652 | full-stack, hard, common | param-bank, param-ui-shell-lists |
| `param-merge` | `Tools/Merge/ParamDeltaAutoMerge.cs` (lines 1-1903, 2566-2927), `ParamRegulationAutoMerge.cs`, `Tools/ParamMerger.cs` | 3,211 | full-stack, hard, common | param-delta-patcher, param-upgrader |
| `param-merge-full-mod` | `Tools/Merge/ParamFullModAutoMerge.cs`, `ParamDeltaAutoMerge.cs` (lines 1904-2565) | 2,913 | full-stack, hard, niche | param-merge, sb-scripts, sb-assets |
| `param-map-links` | `Framework/ParamMapReferences.cs`, `Tools/MapPatternLinks.cs`, `MapPatternTool.cs`, `MapPlacementPanel.cs`, `PlacementUsersList.cs`, `RandomAppearPanel.cs` | 2,883 | full-stack, medium, common | param-ui-fields |
| `param-row-name-generator` | `Tools/Row Name Generator/*` | 2,760 | full-stack, hard, niche | param-references, param-data-transfer |
| `param-weapon-generator` | `Tools/Weapon Generator/*` | 2,506 | full-stack, medium, niche | param-references, param-ui-shell-lists |
| `param-ac-assembly` | `Tools/AC Assembly/*` | 1,278 | full-stack, medium, niche | param-ui-shell-lists, sb-containers |
| `param-reloader` | `Tools/Memory/*` | 2,678 | full-stack, hard, common | param-ui-shell-lists |

### Notes per package

- **param-assets.** Part 2 §2 to §4. Deliver typed structs, the project override rules, the field-name fix for META, and the reference expression parser (`ParamRef`, `FMGRef`, `ExtRef`). Load every file of all 13 game folders in a test. Fixture: dump each META as normalised JSON from the C#.
- **param-bank.** Part 2 §1, §5. Do ER, DS3 and DS2 first: they cover every save shape. Include `StructParam` and a UI-free `load`, `save` and `diff`. `ParamBankSaveTests` (ER, NR, AC6, SDT, DS3) is the test to copy: load, change one value, save, load again, all params present. It needs game data, so also build small synthetic regulations for CI.
- **param-edit-core.** Row uid, all actions, selection, command strings to typed commands. Test undo and redo sequences by comparing written param bytes.
- **param-search-engine** and **param-mass-edit-engine.** Part 2 §7. Fixture: a table of (param, command) → result bytes and message, made by the C# engine. Cover every filter and operation, `!`, `&&`, quotes, variables, a failing command in the middle, and every value type.
- **param-references.** Build a `FieldDecoration` list per cell in the backend (label, hint, link, menu entries) and render it once in the web UI, rather than one UI component per decorator class. The graph data functions are `ParamUtils.getCalcCorrectedData` and `getSoulCostData`; fixture both.
- **param-ui-shell-lists.** The biggest UI package. If one agent cannot finish it, split off `ParamListCategories`, `ParamPinGroups` and `ParamEditHistoryTool` (1,336 lines); nothing depends on them.
- **param-ui-fields.** Keep the commit rules of §2. Works without any provider from §7.
- **param-ui-mass-edit.** `ParamStructuredMassEditPlanner` has no UI: port it first and test it alone. Scopes, comparisons and operators are its enums. AutoFill completes the command text from the engine's own help and argument tables, so read those from `param-search-engine` and `param-mass-edit-engine` instead of copying them.
- **param-finders-compare.** The filter store is in part 2 §3. Rules are mass edit selectors.
- **param-data-transfer.** Part 2 §6 for CSV; §5 for names. The CSV importer builds one action or fails whole.
- **param-delta-patcher.** Part 2 §6. Old patches with position rows for table params convert on read (`ParamRowGroups.ConvertPositionRows`).
- **param-upgrader.** `Tools/Upgrader/*.cs` has no UI and no `ProjectType`: port one to one. Fixtures from the bundled `Upgrader Diffs` and small synthetic regulations. `RegulationDiffBuilder.Verify` checks that a built diff rebuilds the older version exactly; keep it.
- **param-merge.** The engine (`ParamDeltaAutoMergeEngine`) works on patches only. Three strategies (stop, prefer first, prefer last) and five resolutions (unresolved, earlier, later, manual, source). Row and group choices are applied before field choices, and applying is idempotent. Sources of an older regulation go through the upgrader first. Settings are in the project descriptor: `DirectMergeSources`, `DirectMergeOutputPath`.
- **param-merge-full-mod.** Merges whole folders: single copies, identical files, regulation through `param-merge`, BND3/4 entry by entry (nested too), then GPARAM, EMEVD, ESD, TAE, FX and MATBIN by their own engines, which live in those editors (`GparamFullModMerge`, `EmevdFullModMerge`, `EsdFullModMerge`, `TimeActFullModMerge`, `FxFullModMerge`) and belong to those areas. Without an engine, fall back to a whole-file conflict. Skips `.smithbox` and `project.json`, writes `SMITHBOX_MERGE_REPORT.txt`. Do it last. The callbacks that read the game files for it are in `ParamDeltaAutoMerge.cs` lines 919-1125. It is shown by `Editors/Project Editor/GUI/ProjectToolWindow.cs`.
- **param-map-links.** Buttons appear only when the row names a map or asset. The item lot functions differ per game only in where they look; make one function with a table.
- **param-row-name-generator.** Reads time acts and Havok behaviors in the background (`RowNameAnimationIndex`), so animation names also need the TAE and behavior loaders. Works without them for other params.
- **param-weapon-generator.** `WeaponGeneratorCore` is pure param logic. Text goes through the Text area's edit API in the same undo step.
- **param-ac-assembly.** `AcDesign` is a format: put it in `sb-scripts` or a new crate with byte round-trip fixtures. Header, sections and trailer are kept as read; optional `ASMC` zlib wrapper. Editing one binder entry with whole-file before and after per undo step.
- **param-reloader.** Windows only; hide it elsewhere. Part 2 §8. Pure parts to unit test: AOB pattern scan, offset paths, row and bitfield bytes, call stub bytes. `src/Smithbox.Program/Memory/GameLink.cs` does similar work for the map link, so share one process memory crate.

## 9. Coverage

All 184 `.cs` files in the folder are in exactly one row of §8 or in §6, except four that are split by function: `ParamData.cs`, `ParamUtils.cs`, `RowNameHelper.cs`, `ParamDeltaAutoMerge.cs`.
Read by this area but owned by others: `Editors/Project Editor/Utilities/ProjectUtils.cs`, `Editors/Project Editor/Metadata/GUI/*` (the META, enum and annotation editors; they write the project copies of part 2 §2), `Editors/Common/*`, `Editors/Common/Decorators/ParamReferenceHelper.cs`, the MCP param tools and `SoapstoneService`.
