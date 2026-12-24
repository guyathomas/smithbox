# Shared architecture of the Tauri 3 rewrite

Every package is written against this. `decisions.md` holds what was settled before it, the `map-*.md` files say what each
package covers. The C# program is the reference for behaviour; where this document and a map disagree about *structure*,
this one wins. Sketches marked **tried** were compiled and run outside the repository; the others are designs.

| Section | File |
|---|---|
| 1 Decisions, 2 Crates, 13 Waves, 14 Merged, added and split, 15 Risks | this one |
| 3 UI, 8 Properties, 10 Input, text and themes | [architecture/ui.md](architecture/ui.md) |
| 4 Contract, 5 Documents and undo, 6 Saving, 7 Compatibility | [architecture/backend.md](architecture/backend.md) |
| 9 Viewport | [architecture/viewport.md](architecture/viewport.md) |
| 11 Tests, 12 Working in parallel | [architecture/working.md](architecture/working.md) |

Wave 1 has its own specification: [wave-1.md](wave-1.md).

## 1. Decisions in short

| Topic | Choice |
|---|---|
| Host | Tauri 3 (3.0.0-alpha.7, pinned exactly), used by `tauri/app` only |
| UI | Svelte 5 (runes), Vite 8, TypeScript 6.0.3, pnpm, in `tauri/ui` |
| State | Rust owns documents, selection and history. The page holds views of them |
| Contract | One registry of typed commands, for the app or for one project; TypeScript generated from Rust with ts-rs |
| Several projects | Every command, event, task and frame of a project carries its `ProjectId` |
| Ids | `u32` from one counter per project, never used twice. An id alone says which object it is |
| Undo | One history per editor view, as in C#; steps are Rust actions on the project |
| Values | Cross as text, formatted and parsed in Rust only |
| Properties | One `PropertyProvider` over `sb-fields`, one `<PropertyGrid>` |
| Viewport | wgpu offscreen in Rust, frames pulled over a loopback WebSocket into a canvas |
| Files | The same app data, project and JSON files as the C#, readable by both |

## 2. Crates

A crate may use only crates in rows above its own (within a row, only to the left). Only `app` depends on Tauri.
`crates.txt` holds the order and `packages.tsv` the crate and dependencies of every package; `../ci/check-packages.sh`
checks one against the other.

| Layer | Crates and the packages in them |
|---|---|
| Formats | `sb-io sb-fields sb-containers sb-params sb-scripts sb-assets sb-havok sb-msb sb-nav sb-mapfiles sb-fx sb-gfx sb-facegen`. Know nothing of projects. script-esd-dlse-edd goes in `sb-fx` |
| Engines, no app types | `sb-fbx` visual-fbx · `sb-fxmodel` visual-fx-model, -runtime · `sb-recast` · `sb-hkgeom` havok-geometry-* · `sb-navmesh` maptools-nav-* but the UI · `sb-collision` maptools-collision-geometry · `sb-anim` havok-anim-codec · `sb-lua` the five Lua language packages · `sb-sound` script-sound-formats · `sb-texture` visual-texture-codec |
| Contract | `sb-contract` arch-scaffold: the types everything above the formats shares (§4, §5) and the service traits. No behaviour of its own beyond the registry |
| Shared logic | `sb-settings` core-settings · `sb-project` core-vfs, core-project-model, renderer-locators · `sb-edit` core-save-undo · `sb-core` core-app-host, core-props, core-reference-helpers · `sb-gameread` core-game-read-* · `sb-process` core-game-link, core-event-flags · `sb-maps` map-read, map-meta, map-query-core |
| Renderer | `sb-viewport` renderer-math-camera, -undo-selection and the calculations of -gizmos-grids (no GPU) · `sb-resources` renderer-material-definitions, -animation-data · `sb-clip` havok-anim-clip, havok-pose-layers · `sb-render` every other renderer-* but -icons and -rendering-tool |
| Editors | `ed-text ed-param ed-project ed-files ed-preview ed-texture ed-material ed-fx ed-facegen ed-projectile ed-sound ed-gparam ed-emevd ed-esd ed-tae ed-animation ed-havok ed-map ed-maptools ed-model ed-cutscene ed-lua ed-tools`, in that order |
| Top | `sb-servers` MCP and Soapstone · `headless` puts the registry together (`headless::register`) and serves it over HTTP, later also WebSocket, for development and browser tests · `app` the Tauri host with the same registry |

A package goes in the crate of its editor. The ones that don't follow from their name:

- `ed-param` also holds param-assets (the data loaders). `ed-project`: core-project-ui, core-metadata-ui,
  core-preferences-ui. `ed-files`: core-file-browser. `ed-preview`: core-composition, core-preview-tools.
- `ed-texture`: renderer-icons, visual-scaleform-reloader. `ed-havok`: Havok and Behavior editors, BHV included.
- `ed-map`: param-map-links, script-gparam-viewport, renderer-rendering-tool, havok-break-data (all need the map session).
- `ed-model`: visual-character-scale. `ed-tools`: param-row-name-generator, param-merge-full-mod, havok-dev-tools.
- UI only (`ui` in the list): core-ui-kit, core-shell-ui, core-code-editor, core-timeline. core-updater-release: `app` and
  `tauri/packaging` (`release/` folders are git-ignored).

**Maps below the editors.** Event scripts, cutscenes, FX, Havok mass edit and models read maps without the Map Editor. So
`sb-maps` holds everything about maps that needs no editor: which maps exist, reading one (`MsbGameAdapter`), entity ids and
names as the file has them, field metadata, and the query and mass edit engine (`Tools/Query` but `MsbFieldPicker`, and
`MsbMassEdit{Operation,Filter,Planner,Applier}`). It always reads the saved file. What the Map Editor has open and unsaved
comes through the `OpenMaps` service.

**Services: against the order.** When a lower crate needs something from a higher one, it uses a trait in
`sb-contract/src/services/`, one file each. The higher crate registers the implementation at start-up. A missing service is
normal: the feature hides itself. `service` gives the one registered last, so a test can put its own in place; `services` gives all, for
`UsedBy`, `Thumbnails`, `FullModMerger` and `ProjectExtension`.

| Trait | Gives | Implemented by | First used by |
|---|---|---|---|
| `Platform` | pick a file, files, folder or save path (title, filters, start folder, remembered place); open a folder or link; message and confirm boxes; clipboard | `app` (core-app-host), with tauri-plugin-dialog and arboard; scripted in `headless` and tests | core-project-ui |
| `OpenMaps` | the maps that are open, with unsaved edits: `read(project, map) -> Option<Arc<MapSnapshot>>` | map-session | script-emevd-core, script-cutscene-core |
| `EntityNames` | the display name of a map entity (an NPC's name, a treasure's contents) | map-entities | script-emevd-ui |
| `TextLookup` | text by role and id, for names beside params | script-text-core | param-ui-shell-lists |
| `UsedBy` | what uses a param row, file or effect. Several can register; the results are joined | each editor's core package | param-references |
| `Thumbnails` | a small picture of a texture, icon or model | visual-texture-core, renderer-icons, renderer-preview-capture | core-file-browser |
| `FullModMerger` | merges one file type, bytes in and bytes out. One per extension | the `-merge` packages | param-merge-full-mod |
| `ProjectExtension` | puts a part, a document or the one hook on written files into each project that opens, before its editors load. Several can register | sb-gameread, sb-process | core-game-read-formats |

A new service is the integrator's change, not a package's.

**Third-party crates** (all entered once, by `arch-scaffold`): tokio, parking_lot, serde, serde_json, ts-rs 12, tracing,
thiserror, fancy-regex, icu_collator, notify, arboard, chrono, indexmap, roxmltree, uuid, windows (Windows only), and in `app`
tauri-plugin-dialog 3.0.0-alpha.4 (on Linux with `default-features = false, features = ["xdg-portal"]`). The later waves add
tungstenite (with the socket for frames), wgpu 31, bytemuck, glam, image, cpal, rmcp and tonic. Ruled out: tauri-specta (its release candidate needs Tauri below
3.0.0-beta and is itself unfinished).

## 13. Waves

[packages.tsv](packages.tsv) is the plan: one line per package with its crate, its wave and what it waits for.
[waves.md](waves.md) lists the same packages in the order of the work.

- **A package starts when the packages it depends on are merged into the wave's branch.** Waves don't hold anything back: a
  package of a later wave may start early if its dependencies are there, on its own branch.
- Waves are the order of the work. What goes into one pull request is decided as it is ready (waves.md). No package depends on one of a later wave.
- When more can start than there are agents, take the package the most others wait for. The check script prints that number:
  after wave 1 it is map-read, renderer-locators, renderer-gpu-core, map-meta and renderer-textures.
- The longest chain is 16 packages. It runs through the renderer, so the renderer starts as early as it can.

## 14. Merged, added and split

The maps name 257 packages. 253 are in the list, 4 are merged, none is dropped, and 9 are new: 262.

| Merged | Into | Why |
|---|---|---|
| script-code-editor | core-code-editor | the same files, listed twice |
| param-settings | core-settings (keys), core-preferences-ui (page) | those two own all settings files |
| core-entity-base | map-entities (data, `PropFinderUtil`), map-read (`MsbEntityIds`), map-scene (`PlacementEntity`), visual-model-core (`ModelEntity`), script-tae-playback (`TimeActModelEntity`) | no universal entity class in Rust: each document has its own ids, `sb-fields` gives the common access |
| core-entity-msb | map-scene (display), map-entities (entity names) | the same reason |

| Added | What it is |
|---|---|
| arch-scaffold | §12 and [wave-1.md](wave-1.md) |
| core-props | §8, so that four editors don't each write a property grid |
| core-timeline | `lib/timeline`: time axis, zoom, playhead, dragging of bars. The Time Act, animation and cutscene timelines build on it |
| map-read | from map-session: `MsbGameAdapter`, the list of map files, reading one map, entity ids. Without open documents |
| map-query-core | from maptools-query-massedit: the engine without its windows |
| map-entities | from map-session: the entity model with transforms, names and references. map-session keeps loading, order, added models, saving and unloading. It writes the types of both first |
| map-scene-dressing | from map-scene: grass, walls, edges and region display. map-scene keeps what the tools need: the viewport window, entity meshes, selection, and the visibility rules |
| visual-model-scene | the viewport half of visual-model-ui-lists and visual-model-core (`ModelViewportView`, `ModelViewportFilters`, the drawing part of `ModelUniverse`), so that the model lists don't wait for the renderer |
| havok-pose-layers | `HavokBehaviorPoseLayers.cs`, which Time Act needs too. It reads objects by field name, so it takes `HavokBehaviorSymbols.GetValue` from `sb-fields` |

**Split differently from the maps**

- map-shell-ui leaves `MapViewportView` and `MapViewportHandler` to map-scene.
- map-list-ui takes `MapListFilterTool` and `PinnedMapStore` from maptools-browsers-validation, since it shows them.
- core-composition takes `FaceGenModel.cs` (with `FaceGenSliderTable`) and `FaceGenModelData.cs` from visual-facegen-core:
  `FaceComposition` reads them and the FaceGen Editor reads `FaceComposition`.
- renderer-animation-data takes `ModelRig` from renderer-animation. It has no GPU code, and composition and the animation
  session need it.
- param-ui-fields ships without references; param-references adds them as decorations. It also takes `ParamStatisticsMenu`.
- core-vfs has all writing of project files (`WriteWithBackup`, `WritePair`) and `ProjectFileStatus`, which the map gave to
  core-save-undo. core-props has the filter syntax of `EditorFilters.cs`, because lists filter in Rust.
- script-esd-dlse-edd is only `EsdDlseConvert` and `EsdBinderEntries`.
- script-text-merge builds the merge panel the other merges use.
- renderer-presenter owns `lib/viewport/canvas`: the canvas and its input. renderer-viewport-ui owns the panels around it.
- maptools-create-prefab, maptools-display-groups and maptools-transform are in wave 5, because they pick, place and show
  things in the map's viewport.

**One owner for shared files**: `PathBuilder` renderer-locators; `ParamLocator` param-assets; `StructParam` param-bank; the BHV
format havok-bhv-backend; `AcDesign` param-ac-assembly; `R/FX` and its shaders renderer-fx; shoebox layouts visual-texture-layout.

**Banks of the Map Editor.** The order is map-havok-banks, map-companion-banks, maptools-collision-world, because walls and
navigation read collision, and collision-world reads both. map-session defines `trait MapBank { load, unload, save, unsaved }`,
each per map, and calls whatever is registered. `HavokNavmeshBank.LoadNVA` took a `MapResourceHandler`; in Rust it returns the
files to show, and map-scene loads them.

## 15. Risks

1. Tauri 3 is an alpha. It is pinned and confined to `app`; the contract would survive a move to another host.
2. Frame delivery isn't measured on WebView2 or with a real GPU. The gate (§9) is in wave 2, before anything builds on it.
3. Microsoft plans to block pages from reaching 127.0.0.1 in WebView2 unless allowed. §9 has the permission and a fallback;
   neither has run on WebView2.
4. No game files here: whole-file parity and the look of the viewport depend on the user's machine and checklists.
5. The property contract was tried with a provider in the tests of core-props; no editor uses it yet.
6. Text fields were tried in Chromium only, pointer lock not at all in WebView2.
7. The Game File Check (`docs/packages/core-game-read.md`) never ran on a file of a real game. A mistake in it holds good files back.
8. Two programs writing the same settings: re-reading narrows the race, it doesn't remove it.
9. BC texture encoding can't match the C# encoder byte for byte, and Oodle needs the game's DLL.
10. HKS scripts can be decompiled but not compiled, so their fixtures need sample files.
11. On macOS, Quit from the Dock and logging out end the program without asking (§10). Unsaved files go to `.recovery`.
12. The dependencies were taken from the maps by hand. One that is missing there is missing in the list.
