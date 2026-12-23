# Findings on the first design

What critics found in `architecture.md` and `waves.md`. They are not in those files yet unless the hand-over says so. Settle the ones marked `blocks` before `arch-scaffold` starts.

## parallel

### 1. (blocks) bindings/<crate>.ts is one generated, committed file per crate, but several packages of the same crate run side by side. Each package that adds a command must regenerate it, because a test fails when it is out of date. So parallel packages conflict on the file, or fail each other's test.

Evidence: architecture.md §3: `bindings/<crate>.ts generated, committed, never edited`. §4: the registry "writes bindings/<crate>.ts. A test fails when the file is out of date". §12's list of what a package owns doesn't mention it. I counted from scratchpad/waves/{deps,crates}.txt: 121 packages share a crate with another package in the same stage. The largest groups are 9 in ed-param (wave 3 stage 1), 8 in ed-maptools (wave 5 stage 2), 7 in sb-render (4.1), 6 in ed-map (3.3) and 5 each in ed-map and ed-maptools (4.2). The `Commands` interface that types `call` and `mockBackend` has the same problem.

Fix: Generate one file per module: `ui/src/bindings/<crate>/<module>.ts`. Each exports its own `Commands` part, joined by `declare module` interface merging or by index files that arch-scaffold writes once for all modules. Add the file to the package's owned list in §12 and make the up-to-date test run per module.

### 2. (blocks) The base contract has no home and no owner. The document never says which crate and package define Registry, Project, ProjectPart, TaskContext, AppError, Action and Changes. It also doesn't say how a crate registers its parts, property providers, service implementations, or its load, save and unsaved-files hooks. As a result, core-props and core-app-host, which run in the same stage, both depend on something neither is told to write.

Evidence: §4 gives `Registry` only `query`, `edit` and `task`, and §12 has arch-scaffold create "every crate and module with an empty register", which needs the type to exist first. The only owner named is `lib/api: core-app-host`. §2 puts core-app-host and core-props in sb-core, but sb-settings, sb-project and sb-edit are left of it and may not use it, although they also have commands (settings, undo, unsaved files). §8 needs a provider registry and `resource` from lib/api. Both packages are wave 1 stage 5, and waves/deps.txt lists core-props without core-app-host. 146 packages depend on core-app-host.

Fix: Add a small crate, for example `sb-contract`, left of sb-settings, written by arch-scaffold. It holds Registry, AppError, TaskContext, Project, ProjectPart, Action, Changes, HistoryId and the events. Give the editor registration one struct with parts, providers, decorators, services, load, save, unsaved and close hooks. Have arch-scaffold also write lib/api with the mock transport. If not, put core-app-host in a stage before core-props.

### 3. (blocks) The map query and mass edit engine is in the wrong place. It sits in maptools-query-massedit (ed-maptools, wave 4 stage 2, behind map-shell-ui). Packages in ed-fx, ed-havok and ed-map need it earlier or in the same stage, and all three crates come before ed-maptools, so they may not use it.

Evidence: - FX Editor/Framework/FxExternalReferences.cs:193 and 261 use MsbQueryMatcher and MsbQueryRunner (visual-fx-edits, wave 3.2).
- Map Editor/Framework/NrAttachPointLocator.cs:93 and NrPlacementIndex.cs:119 call MsbQueryRunner.ReadMsb (map-placement-rules, 3.3).
- Havok Editor/Tools/MassEdit/HavokMassEditPlanner.cs:35, 219, 245 and 301 use MsbMassEditStep and MsbMassEditPlanner (havok-behavior-tools, 4.2, same stage).
- Map Data/MsbEntryColumns.cs:193-250 and MsbEntryView.cs:62-73 use both (map-data-ui, 4.2, same stage), and MapMsbPropertyView uses MsbQueryMatcher (map-properties-ui, 4.2).
The maps say so too: map-maptools-2 says "Deliver the query engine first: other packages, the FX Editor and the MCP server use it", and map-havok-2 lists "map mass edit operators" as outside. None of these edges are in waves/deps.txt.

Fix: Split the package. Put `map-query-core` (Query/* and the UI-free part of Mass Edit: Planner, Operation, Applier, Filter) in a crate without app types left of ed-fx, for example a new `sb-mapquery`, or next to sb-fields for the generic operators. Schedule it in wave 3 stage 1, on sb-msb, map-meta and the MSB adapter. Leave the search and mass edit windows in maptools-query-massedit.

### 4. (blocks) Reading maps outside the Map Editor (MsbGameAdapter, MapBank, MapContainer) is only in ed-map, the third to last group of editors. Lower crates that run earlier or at the same time need it. The document only has a rule for this ("declares a trait") and names no trait, method or author for these.

Evidence: - EMEVD Editor/Data/EmevdMapEntities.cs:28-29 reads MapData.PrimaryBank.Maps and MapContainer (script-emevd-core, wave 3.1). map-session is wave 3.2.
- Cutscene Editor/Framework/CutsceneCast.cs:47, 105 and 135 do the same (script-cutscene-core, 3.1).
- FxExternalReferences.cs:65 and 168 use MsbGameAdapter (visual-fx-edits, 3.2).
The three edges are missing from waves/deps.txt. §2 mentions "entity names" as one example trait and defines none. `sb-core/src/services/` also isn't in §12's ownership list, so several packages would add to its `mod.rs`.

Fix: Move the UI-free part of map-session (MsbGameAdapter facade, map file list, read one map, entity ids and names) into a crate below ed-fx, scheduled in wave 3 stage 1, with map-session on top. Write the remaining traits (entity names, used-by, thumbnails, FullModMerger, open map containers) into sb-core/src/services in arch-scaffold, one file per service, with the implementing package named in §2.

### 5. (blocks) map-companion-banks, map-havok-banks and maptools-collision-world are planned side by side in wave 3 stage 3, but they depend on each other in code. map-session also calls the banks when it unloads a map, yet it comes before them.

Evidence: - NavigationBank.cs:40 holds `Project.Handler.MapData.HavokNavmeshBank`, and WallBank.cs:848 calls `HavokCollisionBank.GetTagDocument` (companion needs havok banks).
- FirstPersonCollisionWorld.cs:265 uses HavokCollisionBank and :362 uses PrefabAssetBank (collision-world needs both).
- MapUniverse.cs:283 and 763-769 load MultiPlayerWallBank and call OnUnloadMap on WallBank, EdgeBank, NavigationBank, NvmBank and NgpBank.
- HavokNavmeshBank.cs:460 takes a MapResourceHandler, which is map-scene's (wave 5).
deps.txt gives map-companion-banks only map-session and nav packages, and maptools-collision-world only collision-geometry and map-session.

Fix: Order them map-havok-banks, then map-companion-banks, then maptools-collision-world, in three stages. Have map-session define a `MapBankHooks` trait (load, unload, save, dirty files per map) that each bank registers, and drop MapResourceHandler from the bank's API in favour of a list of files to show.

### 6. (blocks) ed-preview and ed-facegen need each other, which the crate order forbids, and the two packages run in the same stage. The document states there are no cycles.

Evidence: Common/Utils/FaceComposition.cs:82 uses FaceGenSliderTable and :117 uses FaceGenModelData, both in FaceGen Editor/Framework (visual-facegen-core, wave 3.1, ed-facegen). FaceGen Editor/Framework/FaceCheck.cs:73-98 and FaceImport.cs:103 use FaceComposition (core-composition, wave 3.1, ed-preview). In waves/deps.txt neither edge exists, so the cycle check couldn't see it. CharacterComposition.cs:114 and 689-840 also need ModelRig, which is renderer-animation's in wave 4.

Fix: Put FaceComposition in visual-facegen-core and let ed-preview come after ed-facegen, or move FaceGenSliderTable and FaceGenModelData into core-composition. Move the GPU-free ModelRig (bones and reading a model) from renderer-animation to renderer-animation-data (wave 2), which core-composition and havok-anim-session (AnimationMeshSource.cs:35) can then use.

### 7. (blocks) Four viewport packages in wave 5 stage 1 need core-preview-tools, which is in the same stage. script-tae-playback also needs havok-behavior-viewer's pose layers, from a later crate and the same stage.

Evidence: TimeActPlayback.cs:31 and 73, Behavior Editor/Viewport/BehaviorViewer.cs:36 and 51, and FaceGenAnimationTool.cs:24 and 38 each build an AnimationPreviewPanel (core-preview-tools). LuaViewer uses it too. TimeActBehaviorLayers.cs:18-53 and 180 use HavokBehaviorPoseGraph and HavokBehaviorLayerPlan, which are HavokBehaviorPoseLayers.cs (havok-behavior-viewer, ed-havok, after ed-tae). Neither edge is in waves/deps.txt.

Fix: Move AnimationPreviewPanel's playback logic to wave 4 with renderer-animation, and put core-preview-tools one stage before the viewport packages. Move HavokBehaviorPoseLayers.cs (420 lines) out of havok-behavior-viewer into a crate left of ed-tae, such as sb-clip.

### 8. (costly) Some map tools are planned in wave 4, before the Map Editor has a viewport (map-scene, wave 5 stage 1), though they pick and place in it. Their authors can't finish or show those features. The dependency on the viewport that the map stated was dropped.

Evidence: map-maptools-2.md gives maptools-create-prefab "Depends: map-actions, map-shell-ui, renderer-view, sb-params". waves/deps.txt has only `map-actions map-shell-ui param-bank`, and §13 puts it in wave 4 stage 2. CreateAtPointTool.cs:842-998 reads the pick depth of a VulkanViewport and draws an overlay, and CreateAction.cs:522-549 and MassCreateTool.cs:475-478 need the camera and placement position. DisplayGroupTool.cs:169 and 1373 (maptools-display-groups, same stage) read the viewport's RenderScene.

Fix: Move maptools-create-prefab to wave 5 stage 2, beside maptools-transform. Keep maptools-display-groups' engine and presets in wave 4 and state that its viewport part comes in wave 5, or move it too.

### 9. (costly) map-list-ui is planned before the parts it shows. MapListFilterTool and PinnedMapStore are in maptools-browsers-validation, a full wave and three stages later, and that package itself depends on map-list-ui.

Evidence: map-maptools-2.md: "MapListFilterTool and PinnedMapStore come first (`map-list-ui` shows them)". Map Editor/GUI/MapListView.cs:182, 441, 693, 811 and 836 use both throughout. §13 has map-list-ui in wave 4 stage 2 and maptools-browsers-validation in wave 5 stage 3, and §14 doesn't mention the split.

Fix: Move MapListFilterTool and PinnedMapStore into map-list-ui and record it in §14 under "Split differently from the maps".

### 10. (costly) Several packages would write files with the same name in shared folders, because §12 names them by the package name without its area. §3 gives a different rule for the same files.

Evidence: §12 has `ui/e2e/<name>.spec.ts`, `parity-app/Generators/<Name>.cs` and `assets/Localization/*/<name>.json`, where `<name>` drops the area. §3 says `tauri/ui/e2e/<package>.spec.ts` and §10 says `Localization/<language>/<package>.json`. Dropping the area from the 256 ids gives five collisions: param-bank and havok-bank (`bank`), map-fmt-misc and havok-fmt-misc, map-lighting and renderer-lighting, map-properties-ui and havok-properties-ui, core-shell-ui and map-shell-ui. The fixture generators also share one C# namespace.

Fix: Use the full package id in every folder that isn't per crate: `e2e/param-bank.spec.ts`, `Generators/ParamBank.cs`, `Localization/English/param-bank.json`. Correct §12.

### 11. (costly) The stages hold back most of the work. The plan has 28 stages after wave 0, one after another, but the real dependency chain is 15 long. Packages that could start early wait for unrelated ones, and the only exception covers format-only packages.

Evidence: From waves/deps.txt and w.json: the longest chain is 15 packages. The stages per wave are 9, 5, 6, 4, 4 and 2, which is 30 less the 2 of wave 0. A wave 2-6 package waits 11.8 stages longer than its dependencies need, on average. script-text-ui could start at stage 7 but is planned at 21, script-sound-ui also 7 against 21, core-soapstone 9 against 29, visual-material-merge 8 against 29. §13: "a stage needs the ones before it".

Fix: Schedule by dependency: a package starts when the ones it lists have merged. Publish the corrected dependency list as a file in the documentation folder, and keep waves only as the grouping for pull requests. Order the queue by how many packages wait on each one (core-app-host 146, map-session 51, renderer-mesh-proxies 48).

### 12. (costly) The document has no rule for parallel builds, and this machine can't hold many separate build folders. Later crates pull in wgpu and Tauri, and checking one ed-map package means building nearly the whole tree.

Evidence: The machine has 4 cores, 15 GB of memory and 24 GB of free disk (`df`, `free`). Existing target folders are 0.4-1.5 GB each for format crates only, and the small Tauri trial in scratchpad/arch-tauri takes 4.5 GB. §12 requires every package to pass `cargo test -p`, `clippy`, `svelte-check` and `vitest`. There are 28 packages in wave 4 stage 1 and 30 in stage 2. A search of architecture.md for worktree and CARGO_TARGET finds nothing.

Fix: Add a build section to §12. Set a maximum number of agents building at once (2-3 on this machine), a shared or pooled CARGO_TARGET_DIR per slot, reduced debug info, `cargo check` during work and full tests at merge by the integrator, and removal of a worktree's target when its package merges.

### 13. (costly) The canvas and viewport input have two owners, and the timeline component has none. Agents would either write them twice or wait for each other.

Evidence: map-renderer-2.md gives renderer-presenter (wave 2) "canvas component, input, measurements", while architecture.md §3 gives `lib/viewport/ canvas, input, camera panel` to renderer-viewport-ui (wave 3 stage 6). map-script-2.md says the Time Act, animation and cutscene timelines "need the same base (time axis, zoom, playhead, bar drag): agree on one before starting". architecture.md doesn't mention it. deps.txt silently makes havok-anim-timeline-ui and script-cutscene-ui wait for script-tae-ui-timeline, whose files, under §12, are in ui/src/editors/tae/, not a shared folder.

Fix: Say that renderer-presenter owns `lib/viewport/canvas` and input, and renderer-viewport-ui owns the panels. Add `lib/timeline/` to §3, built by a small package in wave 2 or by core-ui-kit, and let all three timelines use it.

### 14. (costly) map-scene is too big for the point it blocks. It carries the display half of the map entities, all draw rules, resource loading, grass, wall and edge display, and the moved viewport window. Fourteen of the 34 packages in wave 5 can't begin until it is done.

Evidence: map-map-2.md: map-scene is 6,000 lines, "hard", and depends on the banks and the renderer. §14 adds core-entity-msb's display part and `PlacementEntity`, and MapViewportView.cs (364 lines) and MapViewportHandler.cs (192). waves/deps.txt: 22 packages depend on it directly or indirectly, among them every map tool with a viewport. map-session (7,000 lines, hard) is similar: 51 packages wait on it.

Fix: Split map-scene in two: first the viewport window with entity meshes, selection and visibility rules, which the tools need, then grass, wall, edge and region display. Split map-session into loading and saving (game adapter, order, added models, unload) and the entity model (transforms, names, references), with the types written first.

## fidelity

### 1. (blocks) Keybind remap, settings and opening a project don't fit the contract. All three handler shapes need a project, and no call, event or task says which project it is for.

Evidence: architecture.md §4 defines only query fn(&Project, A), edit fn(&mut Project, A) and task fn(TaskContext, A), where cx.read and cx.edit also take a project. In C#, KeybindsMenu and SettingsEditor work with no project loaded (Smithbox.cs:1059, ProjectOrchestrator.cs:59 and 106-118). The project list, loading and app-data settings exist before any Project does. Several projects can be open with one selected (map-core.md §4.3; ProjectOrchestrator.Projects and SelectedProject). call(name, args), the event table and TaskContext carry no project id. So a text field committed, or a task finishing, just after the user switches project goes to whichever project the dispatcher treats as current. How a handler reads settings, which most list and property handlers need, isn't stated either.

Fix: Add an app-level form to the registry before arch-scaffold: app query and app edit with fn(&App, A), and a task context that can create, load and unload projects. App holds settings, keybinds, localization and the project table. Give every project command, event, TaskContext and frame request a project id, fixed when the call is issued or the task starts, with NotFound or Conflict if that project is gone. State how project handlers get a settings snapshot.

### 2. (costly) Gizmo drags, FX live edits and Mass Edit Preview lose behaviour, because a preview is a real step in the history. It clears redo, marks files unsaved and sends doc-changed on every mouse move. The gizmo also has no permitted way to call it.

Evidence: architecture.md §5: `project.preview` is 'a drag: replaces the gesture's previous step', and execute is 'the only way to change a document'. §4 says the dispatcher alone takes the lock and the renderer never takes the exclusive one, while §9 puts gizmos in Rust next to the renderer. C# differs. GizmoTargets.Preview only calls SetTemporaryTransform on drawables, and Commit executes one compound on release (GizmoTargets.cs:109-131). FxLiveEdit applies the change 'outside the undo stack' and restores the dirty mark (FxLiveEdit.cs:5-10, 47-62). PreviewMassEdit runs the script, undoes it, then restores clean marks, clipboard and variables (MassEdit.cs:78-128), which neither a query (&Project) nor execute can do. The maps already disagree: map-renderer.md §2.10 says temporary transforms, map-map.md §5 says a gizmo drag undoes and replaces its last action.

Fix: Define three separate things. (1) Gizmo: overlay transforms held by the viewport, never in the document, then one normal edit on release sent through the dispatcher. (2) `project.live(gesture, action)`: applied outside the undo and redo stacks, with redo kept and the dirty state restored on cancel unless a save started meanwhile (C# EditState.SavesStarted). Saves and undo take it back first. (3) `project.trial(|p| ...)`: runs under the exclusive lock, always rolls back, and sends no event or dirty change. Correct the line in map-map.md §5.

### 3. (costly) Undo of a multi-map edit is not fully covered. The history API lacks the scoped operations the C# map, model, Time Act and Havok editors depend on, so steps for unloaded documents stay in the stack with dead ids.

Evidence: architecture.md §5 gives execute, preview, cancel, undo, redo, undo-to and compounds. `Action` has only apply and undo. Missing: RemoveActionsTouching and CountActionsTouching, used when a map unloads (MapUniverse.cs:733-742) and shown in the unload prompt (MapListView.cs:983); KeepOnlyActionsTouching (TimeActUniverse.cs:386); TakeHistory and RestoreHistory for parked models (ModelEditorView.cs:462, 489); EditLockReason while maps load (MapEditorView.cs:306); ExecuteAppliedAction for strokes already painted (WallPaintTool.cs:325, NavigationTool.View.cs:321); PushSubManager for Mass Edit; DisplayName, Details and Describe for the history lists. Havok must also keep files used by the history loaded (map-havok.md:61-62). An edit across maps A and B followed by unloading A must drop the whole step.

Fix: Extend core-save-undo in §5. Each step records the documents it touched (from Changes.docs, plus explicit scopes) and has describe(). Add drop_touching(doc) and count_touching(doc), keep_only(scope), take and restore, push_done, a lock-reason hook per history, and docs_in_history() for pinning. State that unloading or replacing a document must call drop_touching, and that DocState then treats the missing step as an unknown state. Test with a two-map edit, unload one map, then undo.

### 4. (costly) DS2 map entities and the Param Editor share the same param rows in C#. The design gives each document its own data and doesn't mention the sharing. If the rows are copied, a Param Editor save can overwrite generator edits made in the Map Editor.

Evidence: MapUniverse.LoadDS2Generators builds entities straight from ParamData.PrimaryBank.Params["generatorregistparam_<map>"].Rows, and MergedParamRow keeps those Param.Row objects (MapUniverse.cs:1230-1300; MergedParamRow.cs). Both editors write the same loose files: the map save through WriteDS2Generators, the param save through SaveParameters_DS2S to Param/<name>.param. map-map.md §2 tells the port to use an entity arena whose 'payloads are the ported format structs'. The map-ds2-generators row (map-map-2.md:165) depends on sb-params but not param-bank. architecture.md §5 covers several histories on one file, not one object in two documents.

Fix: State in §5 that these six per-map params are owned by the ParamBanks part. A DS2 map entity stores (param, row id) pairs. Its actions change rows, including added and deleted ones, through ParamBanks and report both documents. Both saves serialise that one copy and clear the same dirty state. Add param-bank to the dependencies of map-ds2-generators. Test: edit a generator in the map, edit another row of that param in the Param Editor, save params, and check that both edits are in the file.

### 5. (costly) A property target can't identify a Havok object, and is ambiguous for map entities, because it carries only u32 ids and no document.

Evidence: architecture.md §8: `Target { source: String, objects: Vec<u32> }`; §5 says Havok objects, rows and entities have stable ids without saying how far an id is unique. In the ported code ObjectId(pub u32) indexes one ObjectGraph's Vec (tauri/crates/sb-havok/src/value.rs:12, 558), so every open .hkx has an object 0. map-map.md §2 says the UI holds `(map, EntityId)`. sb-params rows have no id except the game's row ID, which isn't always unique (param/mod.rs:67-75). Havok, FLVER, material, FX and map packages would each invent an encoding, although props/edit is the shared command.

Fix: Fix the id rule in §4 and §5 before core-props. Either every id is allocated from one project-wide counter and never reused after a reload, with a table per part from id to (document, local object), or `Target` becomes `{ source, doc: DocId, objects }` with one entry per document for multi-map selections. Say which one actions, lists, selection, Changes and viewport picking use. For Havok, state that inline records are addressed by owner object plus path.

### 6. (costly) The rule for shortcuts while typing is weaker than in C#. Ctrl+V, Ctrl+Z, Ctrl+A and Ctrl+D in a text field would also act on rows, entries or files.

Evidence: architecture.md §10 says only 'No binding without a modifier fires while typing', and map-core.md §3.5 says 'bindings without Ctrl or Alt never fire while typing'. The defaults are Undo Ctrl+Z, SelectAll Ctrl+A, Copy Ctrl+C, Paste Ctrl+V and Duplicate Ctrl+D (Keybinds.cs:578-592), so that rule lets all of them fire. C# blocks them: HavokShortcuts.cs returns on WantTextInput with the comment 'Delete, Copy, Paste and Undo would otherwise act on the files or the action history'. TextShortcuts.cs:66-70 does the same for Delete, Ctrl+Z, Ctrl+D and Insert. ParamShortcuts.AllowContextualShortcuts returns false while any item is active. Pasting text into a param field could otherwise paste rows too.

Fix: Replace the rule: while a text field, code editor or IME composition has focus, no editor binding fires, except an explicit list marked 'works while typing' (Save, toggle tools, focus search and the like, taken from what C# checks before its WantTextInput return). Apply it by action after remapping, not by modifier, so a user's own binding behaves the same. Test each default edit binding with a focused field.

### 7. (costly) Texture export, CSV import, project creation and many other features need system file and folder dialogs, and the design has none. Only `app` may use Tauri, and the dependency list that is 'entered once' has no dialog crate.

Evidence: In C#, `OpenFolderDialog` occurs 54 times in 35 files, `OpenFileDialog` 47 times in 31, `SaveFileDialog` 12 times and `OpenMultiFileDialog` 4 times. An example is TextureExport.SelectExportDestination (TextureExport.cs:108-117), next to an 'open export folder' button that uses PlatformServices.OpenFolder. architecture.md doesn't mention file dialogs or opening a folder. Its third-party list (§2) has arboard but neither rfd nor a dialog plugin. The only hint is map-visual-2.md:281, 'Tauri dialog plugin', which an editor crate can't call and the headless host and mock don't have.

Fix: Add a platform service to core-app-host: pick file, files, folder or save path (title, filters, start folder, remembered location), open folder, and confirm box. Define it as a trait in sb-core, implemented in `app` (rfd 0.18, or tauri-plugin-dialog 3.0.0-alpha.4, both on crates.io) and scripted in headless and the mock so tests can answer it. Expose it to pages as one lib/api call, and add the crate to arch-scaffold's list.

### 8. (costly) The model example in §4 makes the param upgrade one undoable step. In C# it isn't undoable: it backs up the regulation, replaces the bank, and saves at once from the new vanilla regulation. An agent copying the example would allow an undo that the next save writes wrongly.

Evidence: The architecture.md §4 task example is `upgrade`, ending in `project.execute(HISTORY, Box::new(action))` with 'one step'. ParamUpgrader.ApplyPrepared (ParamUpgrader.cs:300-361) writes regulation.bin.prev and stops if that fails. It then sets _params, _paramVersion and _pendingUpgrade, marks every param dirty and calls primaryBank.Save(). While _pendingUpgrade is set, the ER, AC6 and NR saves start from the game's vanilla regulation (ParamBank.cs:2059, 2263, 2466). Undoing the step would restore rows in the old layout and the next save could put them into the new version's regulation. Row name import is likewise not undoable (map-param.md:45), but §5 says execute is the only way to change a document.

Fix: Use another example, such as a CSV import. Add `project.replace(doc, new_data)` for changes that can't be undone: it drops history steps touching the document, sets the dirty state and sends the event. Describe the upgrade as: prepare on a snapshot, check the version, write the backup, replace, save. List row name import, reload and map load as other users of it.

### 9. (minor) Undo and duplicate also change the selection, but an action can't report that, so lists and properties would keep showing the old one.

Evidence: EntDuplicateAction.Execute selects the clones, and Undo selects the originals again (EntDuplicateAction.cs, ClearSelection and AddSelection in both). Actions in the Map, Model, Text and Param folders make 33 such selection calls. Havok and Text undo first go to the changed file or entry (map-havok.md:81; TextShortcuts UndoAndReveal). In architecture.md §5 an action returns only `Changes { docs, ids }`, 'what changed, so the renderer and lists update only that', and execute sends doc-changed. Selection has its own event, view-changed, which nothing in execute or undo triggers.

Fix: Add to Changes an optional `reveal: { view, objects, select }` (or a list of changed views). Project::execute, undo and redo apply it to the view's selection and send view-changed after doc-changed. The assert_undo helper should check it.

### 10. (minor) Search and filter boxes would stop filtering while typing, because the only allowed text inputs commit when the field is left.

Evidence: architecture.md §10: 'All text entry uses the kit's TextField and NumberField; a bare <input> in an editor is a review error', and the sketch reports only through oncommit on blur. In C#, filters apply on every keystroke. ParamRowWindow compares the search string each frame and refilters (ParamRowWindow.cs:178-193). EditorFilters.DisplaySearchbar edits the filter by ref (EditorFilters.cs:46), and the EMEVD Templates list uses it live. InputTextWithHint and the search bars account for over 200 calls. The user's rule is about losing edits, not about search.

Fix: Add a SearchField to the kit in §10: it sends the filter while typing with a short debounce, drops outdated answers, and takes the C# exact toggle, error outline and focus keybind. List it as the only exception to the commit-on-leave rule, and give MCP and tools the same filter command.

## feasibility

### 1. (costly) The frame WebSocket to 127.0.0.1 will be refused by WebView2 once Microsoft turns on Local Network Access checks there. The app would then lose every viewport on Windows without any change on our side. Section 9 covers only the Origin check and the token.

Evidence: Probe: design-probe/web/lna.mjs, Chromium 159, page answered by interception at http://tauri.localhost and at https://tauri.localhost. This imitates WebView2; WebView2 itself was not run. `new WebSocket('ws://127.0.0.1:..')` failed with net::ERR_BLOCKED_BY_LOCAL_NETWORK_ACCESS_CHECKS, and fetch failed for the `loopback` address space. With the permission granted, or with `--disable-features=LocalNetworkAccessChecks,LocalNetworkAccessChecksWebSockets`, the socket opened.

Microsoft's notes for WebView2 SDK 1.0.4392-prerelease (Nov 2026, Runtime 159) say the feature is off by default for now and that they plan to enable it by default. They add COREWEBVIEW2_PERMISSION_KIND_LOOPBACK_NETWORK. webview2-com-sys 0.39.1, which this Tauri uses, doesn't have that value, and wry 0.58.2 src/webview2/mod.rs maps unknown kinds to PermissionKind::Other.

Fix: In `app`, create the window from Rust with `.on_permission_request(..)` that allows `Other` (the kind an unknown value arrives as) for the app's own page. As a second safeguard, pass `additional_browser_args` that disables both features. That call replaces wry's defaults, so repeat `msWebOOUI,msPdfOOUI,msSmartScreenProtection`. Both calls compile on alpha.7 (cargo check on Linux). Add to the wave 2 gate: run once on WebView2 with `--enable-features=LocalNetworkAccessChecks,msWebViewAllowLocalNetworkAccessChecks`. If the socket can't open, `FramePresenter` must fall back to `bytes` over invoke instead of showing nothing.

### 2. (costly) Dragging dock tabs, and every other HTML5 drag, won't work on Windows with Tauri's default window settings. The document never mentions the setting. No planned test would catch it, because they all run in Chromium without Tauri.

Evidence: tauri-utils 3.0.0-alpha.5 src/config.rs, `drag_drop_enabled`: "Disabling it is required to use HTML5 drag and drop on the frontend on Windows since we replace the drag drop handler of WebView2"; the default is true (line 2799). dockview-core 8.11.1 with `dndStrategy` unset ('auto') uses HTML5 drag for a mouse (`resolveDndCapabilities` in dist/dockview-core.js). The maps also list drag and drop for EMEVD blocks, model hierarchy reordering and param rows.

Fix: State in section 3 that the main window sets `dragDropEnabled: false` (`disable_drag_drop_handler()`), done by arch-scaffold. Also create dockview with `dndStrategy: 'pointer'`, and give the kit one pointer-based drag helper that all editors use. Nothing is lost: I found no code in src/Smithbox.Program that handles files dropped on the window.

### 3. (costly) The TextField sketch marked "tried" writes the edit to the wrong object when the selection changes while a field is being edited. The document says `oncommit` closes over the object's id when editing starts, but nothing in the sketch does that. In this design the selection lives in Rust and can change from the viewport, MCP or a `navigate` event without the field losing focus.

Evidence: Probe: design-probe/web/src/H3.svelte and Sel.test.ts, run in headless Chromium with the architect's TextField.svelte. Type in the field for row 1, change the selection to 2 by an event, press Enter: the log is `2=ab` instead of `1=ab`. An earlier run with a list that selects on pointerdown gave the same `2=ab`. The architect's five tests use one fixed object, so they pass.

Fix: Make the target an explicit prop. At the first input the field stores `target` and the starting value, compares with that stored value on leaving, and calls `oncommit(text, target)`. This version (design-probe/web/src/Fixed.svelte) passes the event test. Capturing only the callback isn't enough, because an inline arrow reads the reactive id when it is called. Put both cases, a selection event and select on pointerdown, in core-ui-kit's required tests.

### 4. (costly) "If the page dies or reloads, nothing is lost: the page asks for its views again" doesn't hold on Windows and Linux. Tauri gives no notice there when the page's process dies, so nothing reloads it. The design also suppresses the webview's reload key, so the user is left with a dead window and unsaved edits in Rust.

Evidence: tauri 3.0.0-alpha.7 src/app.rs, docs of `on_web_content_process_terminate`: CEF and WebKit on macOS/iOS are supported, "Other runtimes: No termination notifications are currently available". A search of wry 0.58.2's webview2 and webkitgtk code finds no ProcessFailed or web-process-terminated handling.

Fix: Give core-app-host a page watchdog: the page sends a heartbeat, and after a timeout Rust recreates or reloads the webview. If that fails, Rust shows a native dialog offering to save all. On Windows, also subscribe to `ICoreWebView2::add_ProcessFailed` through `with_webview`. The heartbeat must tolerate a page that is only busy or in the background.

### 5. (minor) File and folder dialogs have no owner and no dependency. The third-party list in section 2, which arch-scaffold enters "once", has no dialog crate, and only `app` may use Tauri. Project creation, import and export packages would each have to stop and ask the integrator.

Evidence: architecture.md section 2 lists arboard, cpal and others but neither tauri-plugin-dialog nor rfd. A loose search for dialog helpers and PlatformUtils matches 110 files in src/Smithbox.Program. tauri-plugin-dialog 3.0.0-alpha.4 exists and compiled with alpha.7 in design-probe/tauri.

Fix: Add tauri-plugin-dialog =3.0.0-alpha.4 to `app`. Define a `FileDialogs` service in sb-core/src/services with open file, open folder and save file. `app` implements it with the plugin; `headless` and the tests return a path set beforehand.

### 6. (minor) On macOS, Cmd+Q would end the program without asking about unsaved files. The rule "the window closes only when Rust says so" relies on close events that this path never sends. This is minor because Smithbox is released for Windows only.

Evidence: Tauri's default macOS menu adds `PredefinedMenuItem::quit` (tauri alpha.7 src/menu/menu.rs), which muda 0.22.3 maps to `terminate:` (platform_impl/macos/mod.rs:972). tao 0.38.0's app delegate implements `applicationWillTerminate:` but not `applicationShouldTerminate:`, and goes straight to `LoopDestroyed`. So there is neither CloseRequested nor a preventable ExitRequested. Read from source, not run on a Mac.

Fix: In `app`, call `enable_macos_default_menu(false)` and build a menu whose Quit item is a normal item that runs the same unsaved-files flow. Quit from the Dock and logout remain uncovered until tao handles `applicationShouldTerminate:`; list that as a known gap and write `.recovery` files on `RunEvent::Exit`.

### 7. (minor) The mouse-look fallback "else Tauri's cursor grab" is not a general fallback. It does nothing on Linux and only confines the cursor to the window on Windows. On macOS it is not a fallback but the only way, since Pointer Lock is always refused there.

Evidence: tao 0.38.0: Linux `set_cursor_grab(&self, _grab)` just returns `Ok(())` (platform_impl/linux/window.rs:797), so the failure is silent. Windows sets CursorFlags::GRABBED, which uses ClipCursor. macOS detaches the mouse from the cursor, which works for looking around. WebKit's UIDelegate.mm denies pointer lock when the app has no `_webViewDidRequestPointerLock` delegate method; wry's UI delegate has none, and WebKit bug 244648 is still open. WebKitGTK allows pointer lock by default (WebKitWebView.cpp).

Fix: Write it per platform in section 10: Pointer Lock on Windows and Linux; cursor grab plus a hidden cursor on macOS. If Pointer Lock is refused on Windows, move the cursor back to the centre with `set_cursor_position` each frame. renderer-viewport-ui should show an error if neither works, and must not trust the `Ok` from Linux.

### 8. (minor) An edit is lost in WebKit when the field is removed from the page while being edited, for example when a virtual list scrolls the row away or an event replaces the panel. The kit commits only on blur, and WebKit sends no blur for a removed element. WebView2 isn't affected.

Evidence: WebKit Document.cpp, `adjustFocusedNodeOnNodeRemoval`, calls `setFocusedElement(nullptr, {.. FocusRemovalEventsMode::DoNotDispatch ..})`. In Chromium 159 the same case kept the edit (design-probe test "field removed while edited keeps the edit" passed), so the planned Chromium tests can't show the loss. The WebKit side comes from its source, not from a run.

Fix: In TextField and NumberField, also run `leave()` from Svelte's `onDestroy` when a draft is open and wasn't cancelled. The virtual list should keep the row being edited mounted.
