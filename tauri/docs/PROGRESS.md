# Progress

What is done, what is being worked on and what comes next. Every pull request of the rewrite updates this file, so main always
says where the work is. The order and content of the packages is in [waves.md](waves.md) and [packages.tsv](packages.tsv);
how to continue the work is in [HANDOVER.md](HANDOVER.md).

**Implementation status**

This checkout contains implementations for 256 of the 262 packages. Five live reloaders have editor-side checks
only. The native surface is conditional on W13. These counts describe the source, separate from native validation
and publication. See [local integration](#local-integration), [editor integration notes](PROGRESS/port-notes.md)
and the [editor and viewport checks](PROGRESS/integration-checks.md).

**Next:** see "What comes next" in [HANDOVER.md](HANDOVER.md). The maintainer's checks on Windows come later and hold up nothing
(2026-12-23); they are collected in [To verify](#to-verify-by-the-maintainer).

## Waves

| Wave | Content | Packages | State |
|---|---|---|---|
| Milestones 1 to 3 | Binary reading, containers, params, scripts, text, models, textures, Havok | | Merged: #1, #2, #3 |
| | Plan, maps of the C# code, design | | Merged: #4, #5 |
| 0 | Elden Ring maps, effects, remaining file formats | 12 of 12 | Merged: #6 |
| 0b | Maps of the other nine games | 6 of 6 | Merged: #8 |
| 1 | Foundation, window, project screen, Param Editor | 16 of 16 written and checked | Merged: #7, #10 |
| 2 | Engines, shared services, renderer core | 42 of 42 | |
| 3 | Editor backends, param tools, first viewport | 59 of 59 | |
| 4 | Editor interfaces, rest of the renderer | 66 of 66 | |
| 5 | Everything with a viewport, map and model tools | 36 of 36 | Native checks pending |
| 6 | Merges, running game, servers, game ports, release | 19 of 25 | Five reloaders unavailable, one native surface conditional |

## Wave 1

"Checked" means that a second agent compared it with the C# and tried to break it, and that its findings are fixed.

| Package | What it is | Written | Checked |
|---|---|---|---|
| arch-scaffold | Shared contract, window, build | yes | yes |
| core-vfs | Reading game archives, writing project files | yes | yes |
| core-settings | Settings, shortcuts, themes, languages | yes | yes |
| core-ui-kit | Interface components | yes | yes |
| core-project-model | Projects, file lists, aliases | yes | yes |
| core-save-undo | Undo, saving, recovery after a crash | yes | yes |
| core-app-host | Open projects, tasks, log | yes | yes |
| core-props | Property grid | yes | yes |
| core-shell-ui | Menus, panels, shortcuts | yes | yes |
| core-project-ui | Creating, opening and changing projects | yes | yes |
| param-assets | Param definitions and names | yes | yes |
| param-bank | Loading and saving params | yes | yes |
| param-edit-core | Editing fields and rows | yes | yes |
| param-search-engine | Search in params, rows and fields | yes | yes |
| param-ui-shell-lists | Lists of params and rows | yes | yes |
| param-ui-fields | The fields of a row | yes | yes |

## Waves 2 and 3

"Merged" also means checked by a second agent, with its findings fixed. Packages that aren't named here haven't been begun.

| Area | Merged | Ready or unfinished, see below | Page |
|---|---|---|---|
| Param Editor | param-references #53, param-upgrader, param-delta-patcher and param-ac-assembly #39, param-finders-compare and param-data-transfer #61, param-mass-edit-engine and param-ui-tables #66, param-ui-mass-edit #75, param-weapon-generator #104, param-reloader #105, param-row-name-generator and param-map-links #138 | | [weapon generator](packages/param-weapon-generator.md), [row name generator](packages/param-row-name-generator.md), [map links](packages/param-map-links.md), [reloader](packages/param-reloader.md), [references](handover/references.md), [finders and CSV](handover/param-finders-data-transfer.md), [mass edit and tables](handover/param-mass-edit-tables.md) |
| Shared interface | core-preferences-ui #16, core-metadata-ui #27, core-reference-helpers #32, core-code-editor and core-timeline #43, core-composition #92, core-file-browser #137, core-preview-tools #142 | | [code editor and timeline](handover/code-editor-and-timeline.md), [File Browser](packages/core-file-browser.md), [previews and recorded cameras](formats/core-preview-tools.md) |
| Running game, file checks | core-game-link #47, core-event-flags #112, core-game-read-formats and core-game-read-havok #60 | | [game link](handover/game-link-and-file-checks.md), [event flags](packages/core-event-flags.md) |
| Text, MCP server | script-text-core #31, script-text-ui #110, script-text-tools #111, script-text-merge #111, core-mcp-host #49 | | [page](packages/script-text-ui.md), [tools](packages/script-text-tools.md), [merge](packages/script-text-merge.md) |
| 3D view | renderer-gpu-core #25, renderer-math-camera and renderer-material-definitions #26, renderer-locators #21, renderer-undo-selection #48, renderer-presenter #46, renderer-textures #58, renderer-animation-data #70, renderer-scene-core #78, renderer-resources #79, renderer-scene-pipeline #81, renderer-shaders-basic #82, renderer-flver-geometry #83, renderer-flver-materials #84, renderer-lighting #85, renderer-shaders-flver-base and -surfaces #86, renderer-mesh-proxies #87, renderer-debug-primitives #88, renderer-gizmos-grids #89, renderer-viewport-host #90, renderer-viewport-ui #91, renderer-shadows-depth, renderer-post-tonemap, renderer-post-screenspace, renderer-fog, renderer-fx, renderer-collision-navmesh, renderer-preview-capture and renderer-animation #142 | | [3D view](handover/3d-view.md) |
| Maps | map-read and map-meta #17, map-query-core #33, map-session and map-entities #67, map-actions #77, map-placement-rules #96, map-check-search #97, map-havok-banks #98, map-ds2-generators #99, havok-break-data #100, map-shell-ui, map-list-ui and map-content-ui #139, map-properties-ui, map-data-ui and maptools-query-massedit #140, maptools-actions-selection #140, maptools-list-files, maptools-obj-export, maptools-asset-transfer and maptools-world-map #141, map-companion-banks and maptools-collision-world #144, map-scene and map-scene-dressing #145, map-lighting #146, renderer-rendering-tool #146 | | [maps](handover/map-editor.md), [the page](packages/map-page.md) |
| Collision and navigation | havok-geometry-read #18, havok-geometry-build #30, maptools-collision-geometry #35, maptools-recast and maptools-nav-model #56, maptools-nav-rules, -nvm, -ngp and -generate #144 | | [navigation](handover/navigation-mesh.md) |
| Event scripts, talk scripts | script-emevd-core #64, script-emevd-ui #111, script-emevd-code-tools #112, script-esd-dlse-edd #40, script-esd-core #62, script-esd-ui #113, script-esd-code #113 | | [event scripts](handover/event-scripts.md), [page](packages/script-emevd-ui.md), [tools](packages/script-emevd-code-tools.md), [talk scripts](handover/talk-scripts.md), [page](packages/script-esd-ui.md), [code](packages/script-esd-code.md) |
| Time acts | script-tae-data #36, script-tae-edit #68, script-tae-ui-lists, script-tae-ui-timeline and script-tae-massedit-ui #114 | | [packages/script-tae-edit.md](packages/script-tae-edit.md), [lists](packages/script-tae-ui-lists.md), [events](packages/script-tae-ui-timeline.md), [Mass Edit](packages/script-tae-massedit-ui.md) |
| Cutscenes | script-cutscene-core #106, script-cutscene-ui #116 | | [core](packages/script-cutscene-core.md), [page](packages/script-cutscene-ui.md) |
| GPARAM | script-gparam-core #57, script-gparam-ui #107, script-gparam-search-massedit #108, script-gparam-transfer #109 | | [GPARAM](handover/gparam.md) |
| Lua | script-lua50-compiler #29, script-lua-lang #37, script-luadec-* and script-lua-sim #72, script-lua-editor #115 | | [Lua](handover/lua.md), [page](packages/script-lua-editor.md) |
| Sound | script-sound-formats #11, script-sound-backend #38, script-sound-ui #115 | | [sound](handover/sound.md), [page](packages/script-sound-ui.md) |
| Models | visual-model-core #23, visual-model-edits #54, visual-model-ui-lists #121, visual-model-ui-props #122, visual-model-check-diff #122, visual-model-search-massedit #122, visual-model-transfer-export #123, visual-model-scene #143 | | [models](handover/model-backend.md), [lists](packages/visual-model-ui-lists.md), [properties](packages/visual-model-ui-props.md), [changes and save check](packages/visual-model-check-diff.md), [search and mass edit](packages/visual-model-search-massedit.md), [transfer and export](packages/visual-model-transfer-export.md), [3D view](packages/visual-model-scene.md) |
| Effects, FBX, projectiles | visual-fbx #19, visual-projectile-sim #65, visual-fx-model and visual-fx-core #71, visual-fx-edits #101, visual-fx-runtime #71 and #102, visual-fx-ui-list #123, visual-fx-ui-tree #124 | | [effects](handover/effects-fbx.md), [effect list](packages/visual-fx-ui-list.md), [effect tree](packages/visual-fx-ui-tree.md), [projectiles](handover/projectile-simulation.md) |
| Faces | visual-facegen-core #103, visual-facegen-ui #125 | | [faces](packages/visual-facegen-core.md), [pages](packages/visual-facegen-ui.md) |
| Animation, textures, materials | havok-anim-codec, havok-pose-layers, visual-texture-codec and visual-material-core #70, havok-anim-clip #93, visual-texture-core #94, havok-anim-session #95, visual-material-ui #117, visual-texture-ui #118, visual-texture-layout #119, visual-texture-gfx-ui #119, renderer-icons #120, havok-anim-editor-ui #132, havok-anim-timeline-ui #133, havok-anim-tools-ui #135, havok-anim-fbx #136 | | [animation and textures](handover/animation-textures.md), [Material Editor](packages/visual-material-ui.md), [Texture Editor](packages/visual-texture-ui.md), [icon sheets](packages/visual-texture-layout.md), [Scaleform movies](packages/visual-texture-gfx-ui.md), [icons of params](packages/renderer-icons.md), [Animation Editor](packages/havok-anim-editor-ui.md) and [its timeline](packages/havok-anim-timeline-ui.md) |
| Havok files | havok-doc-model #69, havok-bank and havok-bhv-backend #73, havok-behavior-core and havok-behavior-ops #80, havok-editor-ui and havok-properties-ui #126, havok-bhv-ui and havok-behavior-views-ui #127, havok-behavior-actions-ui #128, havok-behavior-scripts #129, havok-behavior-tools #130, havok-node-graph #131 | | [Havok files](handover/havok-files.md), [lists](packages/havok-editor-ui.md), [properties](packages/havok-properties-ui.md), [Armored Core VI](packages/havok-bhv-ui.md), [behavior views](packages/havok-behavior-views-ui.md), [behavior actions](packages/havok-behavior-actions-ui.md), [scripts](packages/havok-behavior-scripts.md), [tools](packages/havok-behavior-tools.md), [graphs](packages/havok-node-graph.md) |

Shared by several areas:

- The arithmetic of .NET's `System.Numerics`, `sb_io::numerics`: merged, #9
- Additions of a crate without an editor to each project, the mark of automatic saves, and overlays above the editors: merged, #12
- How every editor reads and compresses the games' files: `containers_game`, `read_options`, `save_compression` and `compress_for_save` in `sb_project::project_model`

## Local integration

These checks include runs before #140 through #145 merged.

At `5285a76cf`, 119 navigation and geometry tests, 46 Model browser tests and eight Mesa scene tests passed. The [animation tests](packages/renderer-animation.md#linux-animation-samples) match one complete C# recording on Linux.
All 44 pose and playback checks passed with both glibc 2.36 and 2.41. File lists and the world map now use one document owner each. Their component and browser workflows passed with synthetic projects.

The nine merge tools passed 89 focused Rust integration tests before #146.
The browser checks wait for panels and count the frames delivered in the measured interval.
The 13 event logic tests passed their original time limits with batched duplication and reused
input sizes. On the merge tools branch at `6d8458a51`, all 1,797 Chromium tests passed in 129
files. Linux lint and the Windows and macOS cross-checks also passed.
The Rust run there had 4,200 passes, six failures and 23 ignored tests. Two Dark Souls II slope
comparisons and two animation samples passed on Debian 12. The slope checks now allow two units
in the last place. Height and mesh checks are unchanged. Fog checks distinguish Mesa versions.
Exposure settled within 0.00022 EV of the target with 510 ms between frames and redraws stopped.

Of 93 browser workflows, 91 passed on that branch. Focused reruns passed after fixing centering
on a Model bone and opening Material Search explicitly. Material, Cutscene and FX checks cover
approving a held write and repeating the save in the editor.

Browser tests cover scrolling on a timeline drag, reloading Game File Check, and using shortcuts
and nested folds without modifying the document.

A map port switches between a source and a destination. Smithbox keeps their two most recent game dictionaries
and the last two bundled versions of each alias list. Reuse requires identical contents. The file dictionary must
also match the game and scan mode. Dark Souls checks unpacked names on each open. Each project still scans for
additions when enabled, reads its own aliases and handles damaged overrides independently.
The project tests cover two different Dark Souls III roots, equal names, changes to the dictionary and strict scanning.
The C# file-list comparison passed for all 39 game and scan-mode combinations.

Project Release uses the row selected in Projects, including closed projects. All 23 Rust checks passed on Linux.
They include replacing a reviewed directory, changing an input or ZIP while preserving length and last-write time,
unexpected settings changes, and explicit exclusions for unreadable folders. The browser created and replaced
an archive, switched to a closed project and checked that the original archive and settings remained intact.
The Lua view keeps valid picker choices available across a battle refresh. Its Chromium workflow passed.

Map Data, selection and mass edit passed the browser scenarios for undo and cancellation. The transfer window supports both the active map and
an explicit destination. The OBJ exporter has one panel and checks replacement approval again before writing.

The DS3 Model Browser workflow copied a piece from another map, rejected an occupied ID and undid the switch
while retaining the created model file. The map scene checks covered overlapping panels, pointer selection,
camera framing and edited collision geometry. The navigation overlay and cutscene camera workflows passed in Chromium.

The preview browser now shares a project refresh across windows and distinguishes a missing model from a graphics
failure. Tests cover two browsers on one project, a third on a separate project, external changes to recorded camera
clips, stopping and reloading a broken animation, and honouring the texture-copy setting in the port dialog.
The rename summary in Map Properties shows which references would change, with a separate count of affected objects.
All 25 [Properties](packages/map-properties-ui.md) browser tests passed, including bulk rename, saved transforms,
frame selection, light atlas choices and retry after a failed game file read. The overlapping viewport test observes two connections for
two canvases when focus moves between them. The Map Data, World Map and List Files suites passed 35 browser tests.
The collision and object creation workflows passed with synthetic maps.

Map Port now checks generated files, binder entries and asset param rows before replacing them. It reports progress in
the tool and attempts to keep a diagnostic report even when conversion fails. Project recovery verifies the identity
and contents of files published before an interruption. Mass delete checks the selected object again before removal.
The [Game File Check](packages/core-game-read.md) window distinguishes an ordinary held save from approval
to retry a tool action. See [editor checks G143–G149](PROGRESS/editor-checks.md) for real-project follow-up.

The editor canvases respond to rendering and frame rate settings. The map overlay follows the active
rotation and translation steps. The 48 canvas and Model Editor tests passed in Chromium. The map scene
also resolves Dark Souls II generators to character models. Map creation and visibility restore the saved
category and tag. All 17 Map Editor panel tests passed in Chromium.

The texture container menu restores the alias truncation preference. All 23 Texture Editor panel tests
passed. In the Param Editor, Jump opens bullet and spell rows in the Projectile Editor and follows face
references into FaceGen. The 33 list tests include a character reassigned while its menu was open.

The character-scaling and model snapshot suites passed 19 and 3 tests respectively. All 33 checks of
held saves and recovery passed, along with the six GPARAM and Time Act viewport tests.
For installer and package checks, see [integration and release](#integration-and-release).

The [Material Editor](packages/visual-material-ui.md) can preview edits on models and maps.
In [Model Properties](packages/visual-model-ui-props.md) the eye next to an EDGE entry selects the
points and frames the entry. The [companion file](packages/map-companion-banks.md) and list writers
now check for external edits before replacing files.

| Packages | Local work and verification |
|---|---|
| core-project-ui | [Project Release](packages/core-project-release.md) scans loose files, saves settings and creates a ZIP with overwrite protection. The linked C# fixture and Rust checks cover exclusion rules and archive contents. |
| script-gparam-viewport | [Map lighting preview](packages/script-gparam-viewport.md) uses the open GPARAM and weather settings. Browser and Vulkan preview tests passed. Real game and weather comparisons remain open. |
| script-cutscene-viewport | [Cutscene viewport](packages/script-cutscene-viewport.md) includes actor and camera playback, picking, sound and subtitle controls. The browser workflow and focused camera and viewport tests passed. |
| core-mcp-tools-scene | [Scene tools](packages/core-mcp-tools-scene.md) register map and model operations and editor captures. All 76 MCP host tests passed, including capture and checks that the current camera and viewport lease survive. |
| map-shell-ui, map-list-ui, map-content-ui | Integrated #139, including the synthetic MSB project. Page, session and headless browser workflows passed. [Map page](packages/map-page.md) |
| map-properties-ui, map-data-ui | Property grid, linked references, connection fields, packed asset masks, editable class tables, overview and comparison. Rust fixtures, component and browser checks. [Map tools](packages/map-data-tools.md) |
| maptools-query-massedit, maptools-actions-selection | Search, guarded preview and apply, file claims, selection groups and grid alignment. Reviewed stale identity and value checks. Query, selection and C# fixture tests. [Map tools](packages/map-data-tools.md) |
| maptools-nav-rules, maptools-nav-nvm | Recovered from the reference sources. Linked C# rule, graph, quadtree and face edit tests. [NVM](formats/nav-nvm.md) |
| param-merge, script-gparam-merge | Reviewed merge plans, guarded output and editor integration. [Param](packages/param-merge.md), [GPARAM](packages/script-gparam-merge.md) |
| maptools-list-files, maptools-obj-export | Integrated file tools, guarded saves, export from loaded models and associated regression tests. [File tools](packages/map-file-tools.md) |
| maptools-asset-transfer | Map piece ports, part duplication, texture scan, paired writes and revision-bound confirmation. Linked C# checks and four integration tests. [Transfer](packages/map-transfer.md) |
| maptools-world-map | Elden Ring and Nightreign menu sheets, tile selection, four information channels and separate undo. C# fixtures, Rust and browser checks. [World map](packages/map-world.md) |
| maptools-nav-ngp, maptools-nav-generate | DS2 and Scholar graphs, collision to walkable meshes, Havok and DS2 rebuilds. [NGP](formats/nav-ngp.md), [generation](formats/nav-generate.md) |
| renderer-animation, renderer-collision-navmesh, renderer-preview-capture | [Animated poses](packages/renderer-animation.md), [geometry](packages/renderer-collision-navmesh.md) and [capture](packages/renderer-preview-capture.md) |
| map-scene, visual-model-scene | Integrated [map view](packages/map-scene.md) and [model view](packages/visual-model-scene.md). Software Vulkan tests. |
| visual-material-merge, script-emevd-merge | [Material merge](packages/visual-material-merge.md) and [event script merge](packages/script-emevd-merge.md) |
| maptools-asset-variant | Fork models and textures, apply HSV shifts, check lineage and revisions. [Variant](packages/map-variant.md) |
| map-companion-banks, maptools-collision-world | Paired saves, undo guards and [companion formats](formats/map-companion-banks.md). [Walking and surface queries](formats/collision-world.md) compared with C#. |
| maptools-nav-ui-view, maptools-nav-ui-edit, maptools-nav-ui-nvm, maptools-nav-ui-ngp | Map navigation tools, including the legacy graph and ladder editors. Fixture and command tests, plus browser edits on NVA data. |
| maptools-first-person-ui, maptools-forbidden-regions | [Walking](packages/map-first-person.md) and [region editing](packages/map-forbidden.md), with an end-to-end test switching between them. |
| maptools-display-groups | [Display groups](packages/map-display.md), inherited masks, presets, collision assignment, preview and undo. |
| core-preview-tools, visual-model-preview-tools | Shared [candidate browser](packages/core-preview-tools.md), clips and [model previews](packages/visual-model-preview-tools.md). |
| renderer-post-tonemap, renderer-post-screenspace, renderer-shadows-depth, renderer-fog | [Tonemapping](packages/renderer-post-tonemap.md), [screen effects](packages/renderer-post-screenspace.md), [depth and shadows](packages/renderer-shadows-depth.md), [fog](packages/renderer-fog.md). Software Vulkan checks. |
| map-lighting, map-scene-dressing | [Lighting data and previews](packages/map-lighting.md), [grass, costume and Sekiro layers](packages/map-scene-dressing.md). |
| script-esd-merge, script-tae-merge, visual-fx-merge, havok-behavior-merge | Synthetic projects exercise [ESD](packages/script-esd-merge.md), [TAE](packages/script-tae-merge.md), [FX](packages/visual-fx-merge.md) and [behavior](packages/havok-behavior-merge.md) merges. |
| param-merge-full-mod | [Full mod merge](packages/param-merge-full-mod.md), conflict choices and output checks. |
| maptools-edge-walls | [Sekiro edge and wall editing](packages/map-ledges.md), including split, duplicate, repair and undo in the browser. |
| maptools-create-prefab | [Blank entries, placement templates, grids and prefabs](packages/map-creation.md). Ten game formats checked in both directions with the C# library. Chromium exercised creation, export, insertion and undo. |
| maptools-collision-ui, maptools-collision-create | Layer and body editing, painting, creation from geometry, outlines and models. Command and browser tests on synthetic projects. |
| renderer-rendering-tool, renderer-fx | [Rendering controls](packages/renderer-rendering-tool.md) and [FX rendering](packages/renderer-fx.md), with software Vulkan readback tests. |
| maptools-port-core, maptools-port-ds3, maptools-port-ernr | [Port planning](packages/maptools-port-core.md), [DS3](packages/maptools-port-ds3.md) and [Elden Ring and Nightreign](packages/maptools-port-ernr.md). Linked C# fixtures and integration projects. |
| visual-character-scale | [Character scaling](packages/visual-character-scale.md), including auxiliary files, parameter updates and conflicts. |
| maptools-light-shell | Shadow-only map pieces and Break Data. Four C# comparisons, four command tests and a DS3 browser workflow. |
| maptools-transform | [Movement, duplication, property actions and snapping](packages/map-transform.md). C# motion comparisons, software Vulkan depth, undo, browser and keyboard checks. |
| maptools-visibility-overlays | [Visibility and viewport guides](packages/map-visibility.md). Nightreign placement, low detail, measurements, compass and enemy ranges. Session, Vulkan and browser tests. |
| visual-model-collision | Collision model editing with undo and protection against stale geometry. Synthetic binder and browser tests. |
| visual-model-edge-grass | Sekiro EDGE and grass editing in the Model Editor. Five unit tests, ten file and viewport checks, and browser tests saving both file types. |
| visual-model-snapshots | Batch snapshots and their command line options. Five unit tests, three Vulkan integration tests and three UI tests. |
| visual-fx-viewport | FX playback with live edits. Four unit tests, two Vulkan integration tests and 18 UI tests. |
| visual-projectile-ui | Projectile properties and trajectory preview. Flight comparisons, unit tests, Vulkan rendering and a browser workflow. |
| visual-facegen-viewport | Face shaping, colors, equipment and turntable controls. Rust fixtures, Vulkan and browser checks including rendered pixels. |
| maptools-live-preview | [Placed effects, lights and animation](packages/map-live-preview.md). Playback, visibility, missing IDs and source selection in software Vulkan and Chromium. |
| maptools-browsers-validation | [Model Browser, identifiers, connections and vanilla comparison](packages/map-browsers.md). Linked C# ranges, Rust selection and undo tests, and Chromium workflows. |
| core-mcp-tools-data | [Data and media tools](packages/core-mcp-tools-data.md). Checked linked C# calls, image comparisons, permissions, rollback and history. |
| core-mcp-tools-scripts | [Script and animation tools](packages/core-mcp-tools-scripts.md). Rust checks and loopback calls including edits, permission checks and undo. |
| core-soapstone | [Opt-in local gRPC service](packages/core-soapstone.md). Tested 14 linked C# wire exchanges, five HTTP/2 integrations and the editor preference in Chromium. Reloading parameters in a running game is unavailable. |
| havok-behavior-viewer | [Behavior clip preview](packages/havok-behavior-viewer.md). Animation catalog and generated character tests with Vulkan, clip resolution and playback in Chromium. |
| script-lua-viewport | [Lua battle simulation and viewport](packages/script-lua-viewport.md). Checked actor and target selection, rendering, walking and simulation with Rust, Vulkan and browser tests. |
| havok-dev-tools | [Developer commands](packages/havok-dev-tools.md). Tested the opt-in guard, protected output paths, a synthetic map, project isolation and stale file pickers. |
| havok-anim-viewport | [Animation viewport](packages/havok-anim-viewport.md). Nine Rust unit tests, the Vulkan fixture, and timeline, opacity and transition checks in Chromium. |
| script-tae-playback | Playback controls, TAE timeline and animation preview. Checked 48 linked C# simulation samples, Vulkan capture, component tests and both headless browser workflows. |
| script-tae-effects-combo | Combo Builder, event effects and clip baking. Rust and Vulkan tests and linked Dark Souls III and Elden Ring bake comparisons passed. The combined browser workflow played a two-entry queue, baked a clip and undid the result. |
| core-updater-release | [Portable builds and updater](packages/core-updater-release.md). The C# release fixtures cover 24 choices. Both the official Linux decoder and the r2168 source recipe reproduced a synthetic two-track FSB sample for sample on Linux. Native packaging checks are pending. |

The resource tests now cover changes in newly selected documents during a pending request. Param and Text reloads retry when a write overlaps their file reads. Save, reload and conflict tests passed.

[Param follow-up](handover/param-finders-data-transfer.md) includes the first-use row-name prompt, inheritance from rows and texts, one-step renaming, field reveal, rule menus and bounds on stale searches. Tested with synthetic projects, the C# search fixtures and the component tests.

Duskbloods projects can recover a binder written under the network-test filename by C#. The next save uses the full game filename and preserves the old binder. Param bank tests passed against the C# save fixtures.

The Time Act scan now has a single owner even across overlapping loads (f50cd5a4b3). The alias browser test waits for the new row before editing it (76983073e). Both fixes were already on main.

The optional project load log records load steps and memory use. The application host tests cover disabled and inaccessible logs, failed loads, and memory sampling while a loader waits.

The [map viewport](packages/map-scene.md) lists the collision layers supported by the game and updates the Model Editor's preferred detail level when the visible layers change.

Desktop preferences now apply bundled and custom fonts, DPI scaling, panel locking, search widths and title headers. Browser checks include script-specific font selection, resizing and removal, and explanations for the Save All and Cancel buttons.

[GPU Crash Diagnostics](formats/renderer-viewport-host.md) can be switched on while editing to identify a failing GPU submission in the log. It remains off by default.

Partial binder saves mark only completed documents as saved. Tests cover concurrent reloads and retrying a missing model sidecar. Changes that have not reached disk remain visible.

The [file checks](handover/game-link-and-file-checks.md) in Text, GPARAM, Material, FX and Texture validate project data. The five corresponding Windows live reload actions remain unavailable. The [native viewport](map-renderer.md) is conditional on measured performance on representative hardware. [Frame Speed](packages/renderer-native-surface.md) saves external browser and unfocused runs as diagnostics and leaves W13 unverified for those runs.

When the webview refuses Pointer Lock, the desktop app and Frame Speed can use the native window
for camera movement. See [the fallback checks](PROGRESS/integration-checks.md#camera-movement-without-pointer-lock)
and W20 for the remaining Windows and Mac checks.

The Mac changes from #134 are on main. See [On a Mac](#on-a-mac) for what was verified there.

The Param merge export confirmation is tied to a specific output and plan. The six focused merge tests,
27 upgrade tests and 19 delta tests passed in a local harness. Full Mod Merge checks the inventory of
the staging folder again after checking the inputs. The 15 publication tests passed on two Linux
filesystems. W45 and W53 cover changes made by another program while the output is being prepared.

Navigation now waits for the requested document and its selection and respects a later change of project.
The combined Map, Model, Time Act and shell run passed 144 browser tests. A subsequent fix guards
the model choice while a binder is being read. The archive dictionary warning filter passed the two
shell and log suites with 38 tests. See [G172 to G177](PROGRESS/editor-checks.md).

The linked FaceGen and Projectile workflows passed in Chromium. Two bullets can have the same ID.
The second now opens its own row in Param. The late project response check and the Time Act
copy and retry tests cover newer selections, a closed tab and an owner that changed while the copy
was loading. Seven Time Act edit cases, three command cases and 21 browser tests passed.
See [G178 to G182](PROGRESS/editor-checks.md).

The merge panels for GPARAM, event scripts, materials, time acts and effects each applied and
saved fixture changes through the editor. The tests checked that both inputs were unchanged.
The ESD panel took a changed event flag from another talk binder and undid the merge.
Project Merge resolved two versions of a file, kept the other files, wrote a report with the
selected version and left both input folders intact. These were headless Chromium runs on Linux.

A save now checks the event data and the time act members that the editor loaded. DS2 regulations
may contain duplicate names on first load. The five regulation cases include selecting the original
member and reporting a change to its identity. The ESD comments checks cover an external edit,
a deletion, separate copies for damaged data and a backup path that is a symbolic link.

### File recovery and Param tools

The [editor checks](PROGRESS/editor-checks.md) include undo after approval. The nine merge
workflows passed together in headless Chromium. In the file system tests, a changed target
can stop a group of writes or a restore, and the backup keeps the original data.
Recovery tests check that only edited maps and Param binders are copied, that both
animation clips needed by a work folder reopen, and that a missing WEM remains unsaved.
An edited model sidecar that disappeared stays unsaved with an error. This differs from
the C# save loop, which skips the missing member.

Param tools read and write named pin groups in the three C# folders. The category editor
writes one file per category to the folder the loader reads. It can import the C# single-file
export without removing the original. Removing a bundled category creates an empty
project override so that restoring the base list can bring it back. An open list updates
after a change. A param can appear in several categories, all referring to the same
document. Arrow keys keep their place across these occurrences and stop at collapsible
headings. Hidden rows stay selected until the user narrows the selection. Filters on
the selection also work inside a semijoin. Edits in another view of the same project
refresh joins, references and saved filter results. The 26 list and category tests include
retaining additional fields on translated names and duplicate languages.

A drag in the Param or FX editor stays with the view and document where it began.
The browser checks reproduce the earlier failures with overlapping IDs in two views
and with a different effect opened before the drop.

The first language choice follows the system locale, including the fallback from
`zh-CN` to `zh`. An existing choice stays in effect. Preferences filter incompatible
compression formats for the selected game. A stored override is shared, and the page
warns when the active game cannot use it. In that case the writer keeps the file's
original compression. The choice still applies to other compatible games.

Script recovery keeps the original script after deleting it, saving a different script with
the same name and undoing both operations. All 19 targeted ESD tests passed, including the
C# project fixture, along with 18 Lua editor tests. All 39 sound tests passed, including the
real vgmstream decoder on synthetic sound banks.

Texture saves check both halves of a split binder. Restore a missing half before retrying.
If both halves are missing, the editor needs every original member to reconstruct the file.
Changed ID tables and name collisions are reported before replacing the target.

After approving a held FX save, save again in the editor. Undo can then remove a merged effect.
Smithbox checks for new IDs and changes to resource lists before writing. Dark Souls II undo
keeps unrelated table rows. FX shows separate tools for effect resources and viewport resources.
The 19 FX merge tests and the three focused Chromium workflows passed.

AC Assembly, Model and Animation also repeat the original save or export after
approval. Tests check design undo, grass and collision edits, and the animation work folder.

The file checker rechecks the destination before repeating an independent save.

Text saves preserve unrelated FMGs. Repeated IDs follow full paths. Identical paths also need
the last saved bytes to match. Approve a retry and save again for those binders.
Demon's Souls saves check for independent changes to the plain binder. The Text suite passed 45 tests.

Param saves preserve changed siblings in packed and loose files. Tests cover normalization,
repairs to row sizes and loose extraction in Dark Souls II. The five Dark Souls II save checks passed.

## Integration and release

The installer uses the manifest in the verified archive to name a new installation. It
checks written bytes against the extracted files, checks the directory contents and asks
again about cancellation before moving the folder. Linux verification passed 19 unit
tests and 11 distribution tests with synthetic packages. The native package is a separate check.

The manual [Tauri workflow](../../.github/workflows/tauri.yml) builds Smithbox, MCP and Frame Speed
on Windows x86-64, Linux x86-64 and Apple silicon macOS. It checks installation and audio decoding.
The artifacts expire after 14 days. Publishing a release is a separate step.

The Linux trial package at `4ff7d6c19` passed installation and decoded the audio sample.
The integration follows #146 (`39e08f1bc`). The [remaining work](plan-remaining.md)
includes native builds and checks with installed games.

## To verify by the maintainer

The lists W (on Windows, with the program), G (with real game files) and O (with the real Oodle library) are in
[to-verify](PROGRESS/to-verify.md).

## What the local checks can't show

On Linux the Windows and macOS cross-checks exclude the desktop app. W13 needs the desktop
release and a C# run with matching frame limits. Run `tauri.yml` before distributing a build.
Native builds have caught issues that passed the Linux checks.

- names of files that differ only in case, and files that are in use or just being removed
- line endings and `\` in paths that tests compare
- the program with its window, and the C and C++ libraries built with Microsoft's compiler
- DirectX 12, WebView2 and the real Oodle library

[Run 31](https://github.com/guyathomas/smithbox/actions/runs/51411092686) passed on 2026-12-23 at `6727fc3af`,
including the Windows tests and Windows program build. That revision predates this integration.

### On a Mac

The first manual Mac check was on 2026-12-25 on Apple silicon with macOS 27. The Rust tests passed on that revision.
The window opened, closed and reopened. The available editors opened with synthetic files. Installed game files, sound
and dragging in the desktop window still need to be checked on the current revision.

What differs there, for who writes tests:

- `sin`, `cos`, `atan2`, `acos` and `powf` round the last digit differently, and the NaN of 0 / 0 is positive on ARM. Fixtures from
  Linux are compared with a tolerance, or without the sign of a NaN
- Metal filters textures differently from Mesa's software card, so pictures aren't equal to the pixel
- a file that was deleted is told as created or renamed once more
- WebKit puts the focus into text fields that a pressed pointer enters

In that run, 65 of 1,632 UI tests failed. Of these, 44 used Ctrl or Home in place of Command.
New checks use the platform modifier. Replace uses Command+Shift+H on macOS so the shell can leave
Command+H to Hide. The editor and shell shortcut checks passed in Chromium on Linux.

The manual workflow now runs Chromium component tests on macOS. Check focus after Escape,
movie panning, clipboard shortcuts and the 3D pointer in the native window.
On Linux, 111 focused WebKit tests passed. They include keyboard, menu and movie controls.

## Known and still open

| What | Where it belongs |
|---|---|
| Saving a large regulation takes 5 to 9 seconds, nearly all of it compression on one thread. Several threads would take about 2; try the result in a game first | sb-containers |
| When the check for unsaved changes fails at exit, the program asks before it closes; C# closes. **For the maintainer to confirm** | core-shell-ui |
