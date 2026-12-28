# Progress

What is done, what is being worked on and what comes next. Every pull request of the rewrite updates this file, so main always
says where the work is. The order and content of the packages is in [waves.md](waves.md) and [packages.tsv](packages.tsv);
how to continue the work is in [HANDOVER.md](HANDOVER.md).

**Current progress**

215 of 262 packages are implemented, including all nine merge tools.

**Next:** [plan-remaining.md](plan-remaining.md) has what is left, in order. The maintainer's checks on Windows come later and hold up nothing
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
| 5 | Everything with a viewport, map and model tools | 5 of 36 | |
| 6 | Merges, running game, servers, game ports, release | 9 of 25 | |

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
| Param Editor | param-references #53, param-upgrader, param-delta-patcher and param-ac-assembly #39, param-finders-compare and param-data-transfer #61, param-mass-edit-engine and param-ui-tables #66, param-ui-mass-edit #75, param-weapon-generator #104, param-reloader #105, param-row-name-generator and param-map-links #138, param-merge, param-merge-full-mod | | [weapon generator](packages/param-weapon-generator.md), [row name generator](packages/param-row-name-generator.md), [map links](packages/param-map-links.md), [reloader](packages/param-reloader.md), [references](handover/references.md), [finders and CSV](handover/param-finders-data-transfer.md), [mass edit and tables](handover/param-mass-edit-tables.md), [patch and regulation merges](packages/param-merge.md), [mod folders](packages/param-merge-full-mod.md) |
| Shared interface | core-preferences-ui #16, core-metadata-ui #27, core-reference-helpers #32, core-code-editor and core-timeline #43, core-composition #92, core-file-browser #137, core-preview-tools #142 | | [code editor and timeline](handover/code-editor-and-timeline.md), [File Browser](packages/core-file-browser.md), [previews and recorded cameras](formats/core-preview-tools.md) |
| Running game, file checks | core-game-link #47, core-event-flags #112, core-game-read-formats and core-game-read-havok #60 | | [game link](handover/game-link-and-file-checks.md), [event flags](packages/core-event-flags.md) |
| Text, MCP server | script-text-core #31, script-text-ui #110, script-text-tools #111, script-text-merge #111, core-mcp-host #49 | | [page](packages/script-text-ui.md), [tools](packages/script-text-tools.md), [merge](packages/script-text-merge.md) |
| 3D view | renderer-gpu-core #25, renderer-math-camera and renderer-material-definitions #26, renderer-locators #21, renderer-undo-selection #48, renderer-presenter #46, renderer-textures #58, renderer-animation-data #70, renderer-scene-core #78, renderer-resources #79, renderer-scene-pipeline #81, renderer-shaders-basic #82, renderer-flver-geometry #83, renderer-flver-materials #84, renderer-lighting #85, renderer-shaders-flver-base and -surfaces #86, renderer-mesh-proxies #87, renderer-debug-primitives #88, renderer-gizmos-grids #89, renderer-viewport-host #90, renderer-viewport-ui #91, renderer-shadows-depth, renderer-post-tonemap, renderer-post-screenspace, renderer-fog, renderer-fx, renderer-collision-navmesh, renderer-preview-capture and renderer-animation #142 | | [3D view](handover/3d-view.md) |
| Maps | map-read and map-meta #17, map-query-core #33, map-session and map-entities #67, map-actions #77, map-placement-rules #96, map-check-search #97, map-havok-banks #98, map-ds2-generators #99, havok-break-data #100, map-shell-ui, map-list-ui and map-content-ui #139, map-properties-ui, map-data-ui and maptools-query-massedit #140, maptools-actions-selection #140, maptools-list-files, maptools-obj-export, maptools-asset-transfer and maptools-world-map #141, map-companion-banks and maptools-collision-world #144, map-scene and map-scene-dressing #145, map-lighting #146, renderer-rendering-tool #146 | | [maps](handover/map-editor.md), [the page](packages/map-page.md) |
| Collision and navigation | havok-geometry-read #18, havok-geometry-build #30, maptools-collision-geometry #35, maptools-recast and maptools-nav-model #56, maptools-nav-rules, -nvm, -ngp and -generate #144 | | [navigation](handover/navigation-mesh.md) |
| Event scripts, talk scripts | script-emevd-core #64, script-emevd-ui #111, script-emevd-code-tools #112, script-esd-dlse-edd #40, script-esd-core #62, script-esd-ui #113, script-esd-code #113, script-emevd-merge, script-esd-merge | | [event scripts](handover/event-scripts.md), [page](packages/script-emevd-ui.md), [tools](packages/script-emevd-code-tools.md), [talk scripts](handover/talk-scripts.md), [page](packages/script-esd-ui.md), [code](packages/script-esd-code.md), [event script merge](packages/script-emevd-merge.md), [talk script merge](packages/script-esd-merge.md) |
| Time acts | script-tae-data #36, script-tae-edit #68, script-tae-ui-lists, script-tae-ui-timeline and script-tae-massedit-ui #114, script-tae-merge | | [packages/script-tae-edit.md](packages/script-tae-edit.md), [lists](packages/script-tae-ui-lists.md), [events](packages/script-tae-ui-timeline.md), [Mass Edit](packages/script-tae-massedit-ui.md), [merge](packages/script-tae-merge.md) |
| Cutscenes | script-cutscene-core #106, script-cutscene-ui #116 | | [core](packages/script-cutscene-core.md), [page](packages/script-cutscene-ui.md) |
| GPARAM | script-gparam-core #57, script-gparam-ui #107, script-gparam-search-massedit #108, script-gparam-transfer #109, script-gparam-merge | | [GPARAM](handover/gparam.md), [merge](packages/script-gparam-merge.md) |
| Lua | script-lua50-compiler #29, script-lua-lang #37, script-luadec-* and script-lua-sim #72, script-lua-editor #115 | | [Lua](handover/lua.md), [page](packages/script-lua-editor.md) |
| Sound | script-sound-formats #11, script-sound-backend #38, script-sound-ui #115 | | [sound](handover/sound.md), [page](packages/script-sound-ui.md) |
| Models | visual-model-core #23, visual-model-edits #54, visual-model-ui-lists #121, visual-model-ui-props #122, visual-model-check-diff #122, visual-model-search-massedit #122, visual-model-transfer-export #123, visual-model-scene #143 | | [models](handover/model-backend.md), [lists](packages/visual-model-ui-lists.md), [properties](packages/visual-model-ui-props.md), [changes and save check](packages/visual-model-check-diff.md), [search and mass edit](packages/visual-model-search-massedit.md), [transfer and export](packages/visual-model-transfer-export.md), [3D view](packages/visual-model-scene.md) |
| Effects, FBX, projectiles | visual-fbx #19, visual-projectile-sim #65, visual-fx-model and visual-fx-core #71, visual-fx-edits #101, visual-fx-runtime #71 and #102, visual-fx-ui-list #123, visual-fx-ui-tree #124, visual-fx-merge | | [effects](handover/effects-fbx.md), [effect list](packages/visual-fx-ui-list.md), [effect tree](packages/visual-fx-ui-tree.md), [projectiles](handover/projectile-simulation.md), [FX merge](packages/visual-fx-merge.md) |
| Faces | visual-facegen-core #103, visual-facegen-ui #125 | | [faces](packages/visual-facegen-core.md), [pages](packages/visual-facegen-ui.md) |
| Animation, textures, materials | havok-anim-codec, havok-pose-layers, visual-texture-codec and visual-material-core #70, havok-anim-clip #93, visual-texture-core #94, havok-anim-session #95, visual-material-ui #117, visual-texture-ui #118, visual-texture-layout #119, visual-texture-gfx-ui #119, renderer-icons #120, havok-anim-editor-ui #132, havok-anim-timeline-ui #133, havok-anim-tools-ui #135, havok-anim-fbx #136, visual-material-merge | | [animation and textures](handover/animation-textures.md), [Material Editor](packages/visual-material-ui.md), [Texture Editor](packages/visual-texture-ui.md), [icon sheets](packages/visual-texture-layout.md), [Scaleform movies](packages/visual-texture-gfx-ui.md), [icons of params](packages/renderer-icons.md), [Animation Editor](packages/havok-anim-editor-ui.md) and [its timeline](packages/havok-anim-timeline-ui.md), [material merge](packages/visual-material-merge.md) |
| Havok files | havok-doc-model #69, havok-bank and havok-bhv-backend #73, havok-behavior-core and havok-behavior-ops #80, havok-editor-ui and havok-properties-ui #126, havok-bhv-ui and havok-behavior-views-ui #127, havok-behavior-actions-ui #128, havok-behavior-scripts #129, havok-behavior-tools #130, havok-node-graph #131, havok-behavior-merge | | [Havok files](handover/havok-files.md), [lists](packages/havok-editor-ui.md), [properties](packages/havok-properties-ui.md), [Armored Core VI](packages/havok-bhv-ui.md), [behavior views](packages/havok-behavior-views-ui.md), [behavior actions](packages/havok-behavior-actions-ui.md), [scripts](packages/havok-behavior-scripts.md), [tools](packages/havok-behavior-tools.md), [graphs](packages/havok-node-graph.md), [behavior merge](packages/havok-behavior-merge.md) |

Shared by several areas:

- The arithmetic of .NET's `System.Numerics`, `sb_io::numerics`: merged, #9
- Additions of a crate without an editor to each project, the mark of automatic saves, and overlays above the editors: merged, #12
- How every editor reads and compresses the games' files: `containers_game`, `read_options`, `save_compression` and `compress_for_save` in `sb_project::project_model`

## Opening projects

A map port switches between a source and a destination. Smithbox keeps their two most recent game dictionaries
and the last two bundled versions of each alias list. Reuse requires identical contents. The file dictionary must
also match the game and scan mode. Dark Souls checks unpacked names on each open. Each project still scans for
additions when enabled, reads its own aliases and handles damaged overrides independently.
The project tests cover two different Dark Souls III roots, equal names, changes to the dictionary and strict scanning.

## Saving and undo

Grouped writes record which documents reached disk. A failed sidecar keeps the affected document dirty.
Reads of a split binder can reserve both files. Creating a new map model checks both regular and compressed names.
Independent undo applies only to actions that explicitly support it. Structural edits still undo in order.
The save tests cover concurrent reloads, backup path collisions and rollback on failure.

## Saving several new files together

The project now checks each file it has just installed before moving it to the backup folder during rollback.
If another program has edited or replaced one of the files, the project keeps that version in place and reports it.
The other companions can still be recovered. The same checks protect a temporary file between writing it and
renaming it. Saving to a busy folder on Windows repeats the destination checks before each retry.

Five staging tests and 21 project file tests passed on Linux. Sharing violations on a Windows drive still need
a native check.

## Confirming project files before publication

Grouped creates recheck the destination of every file immediately before publishing it, including links and
compressed companions. Project settings have a guarded write for rechecking both the previous values and
the selected project. A failed Windows rollback leaves the source file's attributes alone.

The VFS tests now cover a moved parent and a late plain companion. All 23 passed on Linux. Windows checks
use the full file ID on filesystems that supply it and the legacy file index on older volumes.
Native Windows file replacement and sharing checks remain in the manual verification list.

## Wrapped rows in file lists

Lists with long paths can measure wrapped rows while keeping the visible item in place. Fixed-height lists keep
the existing path. Browser tests cover measuring, updating and finding rows by their position.

## Project Release

The Projects page can now build a ZIP from the selected project, including one that is closed. Review the
included files, sizes and exclusions, choose the output folder and archive name and confirm any replacement.
Settings are stored per project. If an input, the project selection or the destination changes, refresh the
review before releasing. See [Project Release](packages/core-project-release.md) and W61.

The scanner and archive layout match the C# fixture. The 23 Rust tests passed on Linux, including settings
edits during publication, cancellation and folder replacements. The browser test created and replaced a ZIP
and selected a different closed project without changing the first archive.

## Optional project load log

With the project load log enabled the application records editor timings, memory samples and errors
in `project_load_log.txt`. The log is flushed during loading. Opening a project still works when neither
the program folder nor the application data folder accepts the log. The application host tests exercise
those cases and check that the option can be turned off. See W57.

## Changes while switching documents

When a panel is switching from one set of documents to another, a change to the new set can arrive before the
selection query finishes. The resource now checks those events against the answer as well. The browser tests
cover both filters and a burst of events that should require just one new request.

## List selection and keyboard menus

Lists can keep the cursor visible when long rows wrap. Editors that extend a range from the active item can
now retain that anchor when another item is toggled. Shift+F10 opens a menu even if a WebView only sends the
key event. The browser tests exercise resizing, scrolling, compact mode and menu focus.

## Code Editor clipboard

If a WebView cannot perform the requested clipboard operation directly, the editor uses the system clipboard.
A cut removes text only after the copy succeeds and the same document and selection are still active.
The tests also cover whole lines, multiple selections, delayed replies and the menu at the caret.

## Reloading parameters and text

A reload can overlap a save in another editor. The Param and Text Editors now repeat the read when the file
changed during the load, so the bank receives the saved version. The save tests exercise the retry and the case
where the original read can be kept.

## Duskbloods project files

When the main binder is absent, the Param Editor can open an older project saved under the network-test file name.
Saving uses the full game's file name and leaves the original copy in place. A regression test covers loading,
editing, saving and opening the result.

## Property navigation and help

The grid can reveal a field when the matching target and rows are ready, distinguish the field label from its value
in a context menu, and show help from an icon. Panels may choose whether to highlight modified fields. The shared
search can include a translated name while retaining the internal name for exact searches.

## Modified Filter in mass edits

The row list and Mass Edit use the same Modified Filter. When editing a rule, the selector offers parameter and
row filters without offering the rule itself. Recursive use is diagnosed before changing any rows. The tests
cover rule editing, text-based searches, and row selection in the mass edit preview.

## Row names and field navigation

The Param Editor offers built-in names when a new project first needs them. Row names can also come from
text or other rows. ID and name edits share an undo step. A finder result opens its target field after the
new selection has loaded. The checks for a new project and reopening it are in W54.

## Param field details

The field menu shows the description, data type, range and internal name. The help setting switches
between a tooltip and a help button. Vanilla Highlight also applies to changed values in a single row.
The metadata reader preserves the ordering of inline options.

## Param lists and tables

Changing row wrapping, compact mode or table borders preserves the current scroll position and cursor.
Duplication waits for the current offset preferences in both the list and the table. See W55 for the
field menu, tooltip, compact layout and long-name checks.

## Remember merge source folders

A file or folder picked for an editor’s merge becomes its starting directory for subsequent choices. Switching views or changing the source kind during a native dialog leaves the new form alone. The file menu and panel share the choice.

## Apply desktop preferences

Use configured font slots with size and type checks, and respect display scaling, dialog and panel movement, title bars and search controls. Reuse one localization dictionary per locale with English fallback. The preferences describe the project load log and font fallback. Monitor changes and native font choices are tracked in W59.

## Preserve tool links and shortcut behavior

Old links can open a renamed tool without adding a duplicate entry in the list. A command can read its repeat preference on a held key.

## Check editor output files

File checks in the Text, GPARAM, Material, FX and Texture editors inspect the selected content, report its source and size, and leave open edits in place. Saved Scaleform movies are checked on disk. The five Windows commands for modifying a live game remain unavailable. See W60 for the manual file checks.

## Material merge menu

The Material Editor’s Data Transfer menu opens its Merge panel. A menu test checks the item and destination.

## Refresh transferred materials

The Material Editor refreshes a saved MATBIN binder and its name index without reloading other binders. The revision check guards an in-flight bank load. The project exposes material definitions to preview and map loaders, and TPF name scans share the reader in sb-assets.

## Refresh transferred textures

Keep the texture browser and documents in sync after saving a transfer. Preserve open edits to other textures, retain binder details when copying entries, and guard saves against concurrent source changes.

## Edit Sekiro edge data

The shared EDGE editor checks chain structure and edits grapple and hang points, handles, links and wall flags. Binary fixtures cover extension, splitting, joining, broken chains and repairs.

## Collision picking and first-person movement

The collision reader gathers placed mesh triangles and their material keys for the brush and first-person controller. The controller checks capsule sweeps, steps, clearance and ground contact against the C# fixtures.

## Keep existing map name data

The map name table supports restoring a complete saved file, including duplicate IDs and unknown data. Updating one object changes each matching entry. Editor importers can reuse the project locator’s map ID check.

## Reserve backup names before writing

A grouped save refuses an output routed through another member’s backup path before it creates directories. Tests cover case differences, .prev, game-folder .bak and saves that disable backups.

## Test the platform’s primary shortcut key

The script, animation, preferences and timeline tests use Command on macOS for editor shortcuts and modified clicks. Timeline pointer events use the same physical modifier as the keyboard.

## Exercise Param and preferences workflows with isolated browser projects

The core and Param workflows share the headless test launcher. Each project keeps a separate settings folder and port. Browser checks cover the custom English font, a combined ID and name edit, wrapped rows and undo. The prebuilt binary and port overrides are optional.

## Keep the editor dependencies in use

The code editors import CodeMirror commands, state and view directly. The UI no longer installs the unused aggregate package and the extra extensions it brought in.

## Guard saves and recovery against redirected paths

The project checks file identity and parent paths before ordinary writes, backup moves, rollback and journal replay.
This includes hard links to game files and project folders opened through a stable alias. Failed exclusive moves leave
the other writer's file in place. The virtual file system suite passed all 54 tests, including repeated concurrent saves.

## Property grid menus follow the selection

When the next selection is still loading, editor actions wait for the fields they belong to. An open menu
closes on a selection change. An in-progress field edit still applies to its original object. Both menu cases have
browser regressions, alongside the existing edit test.

## Script comparisons and edit review

Event scripts and talk binders can load the original game version for comparison. EMEVD edit review reports
problems with their line numbers and handles repeated copies of a conditional instruction with distinct parameters.
Unreadable talk entries retain their names so that the comparison can distinguish an error from a deletion.

## Material copies for asset variants

Sampler replacements belong to the inserted material. Undo removes the copy without touching the source.
The Material Editor also exposes shader use counts, colour fields and stable identifiers for analysis findings.

## Independent audio for previews

Timeline playback can resolve a numeric event ID using the Sound Editor's index and play overlapping sounds.
An idle voice checks the file and subsong before reusing a source. Preview voices do not take over the editor's player.

## Restore relative links on rollback

A project opened through an alias may use the same folder throughout a save. If the original path starts
pointing elsewhere, file creation stops. A relative link moved to backup keeps its identity even when its target
cannot be reached from the backup folder. Rollback puts back the link with its original spelling.

## Map searches retain object identity

Search results keep the map entry's type, ID when available, and the number of matching names in the file.
Before applying a change or deletion the query engine checks that the requested entry still matches, including
duplicate entries excluded by the filter. Open map edits carry that identity through to the editor.

## Editor scenes and map tools

The Map, Model, Cutscene and FX Editors now share the updated camera, renderer and resource loading code.
This includes lighting and weather, collision surfaces, region icons, overlays, model previews and navigation
editing. The Map Editor can move and transform selections, edit world map data, transfer parts and textures,
work with patrols and lists, build maps and export selected geometry. The Model Editor can edit collision and
inspect materials in the viewport.

The combined editor targets pass Clippy and the page passes the Svelte check. The reference comparisons include
depth, fog, lighting and rendered effect fixtures. The [editor checks](PROGRESS/editor-checks.md) cover game
installations and device-specific behavior. Software Vulkan results do not establish physical GPU performance.

## Light Shell and Break Data

Map pieces can generate geometry for shadow shells and break data. The converter uses the map's own naming and texture rules.
Compare the converted geometry against the C# fixtures and try the lighting and destruction checks in G118.

## Map prefabs

The Map Editor can export selected objects to a project preset, inspect saved presets and insert a copy as an undoable
edit. The linked C# generator and browser test cover the file format and editor workflow. Check placement and references
across two loaded maps in G112.

## Recovery of interrupted saves

A multi-file save records the identities and contents of its staged files. Recovery checks the files that already reached
their destinations before installing any remaining companions. It keeps recovery material when a file has been replaced,
even if the replacement has the original length and modification time. A reviewed destination can also be rechecked when
an editor is ready to write. The Linux substitution regression reproduced the overwrite before this change.

## Changes during a map query

Mass delete rechecks each selected entry, including an entry with a unique name. An edit to the entry after review
makes the result stale. Closed maps keep the destination review from before reading through the final write.
G146 covers both live and saved maps.

## Light atlas entries

In DS3 and Bloodborne, Map Properties can add a [light atlas entry](packages/map-lighting.md) from a matching texture
and reveal it in Map Contents. It checks the selected model, region and texture again before applying. The four picker
tests passed in Chromium. See G144 for checks with two bakes.

## Effect and animation playback

The FX viewport menu and preview controls share playback state. Switching animations, scrubbing during preparation and
retrying an unavailable clip keep the requested position consistent with the active clip.

## Animation and Behavior viewports

[Animation](packages/havok-anim-viewport.md) draws the character, skeleton and comparison pose. The
[Behavior viewer](packages/havok-behavior-viewer.md) resolves a selected generator to a playable character clip.
An external collision save invalidates a pending binder load. Compare both editors on the same character in G129.

## GPARAM preview

[Viewport Preview](packages/script-gparam-viewport.md) shows a map with the edited lighting and weather before saving.
Use G132 to compare values at different times of day and verify capture and undo.

## Projectile Editor

The [Projectile Editor](packages/visual-projectile-ui.md) edits the selected projectile or spell and previews its
trajectory, trail and impact. G121 covers live changes to effects and Param rows.

## FaceGen viewport

Each [FaceGen view](packages/visual-facegen-viewport.md) keeps its own character resources for sculpting, coloring,
outfits and turntable controls. G123 checks that other views stay unchanged.

## Time Act playback and Combo Builder

[Time Act playback](packages/script-tae-playback.md) follows the linked pose and event windows during playback and
scrubbing. [Combo Builder](packages/script-tae-effects-combo.md) plays transitions with effects, sound and projectiles.
Compare an individual clip and a chained attack using G125 and G128.

## Lua battle simulation

The [battle simulator](packages/script-lua-viewport.md) reads an edited goal and displays character, target, movement
and attack state. G130 covers changes to the active goal and scene.

## Developer panel

[Developer tools](packages/havok-dev-tools.md) are available in Projects when enabled in Settings. G131 covers
creating output, checking the sources and retrying with an occupied destination.

## MCP tools for editors

The MCP host exposes [data](packages/core-mcp-tools-data.md), [script](packages/core-mcp-tools-scripts.md) and
[scene](packages/core-mcp-tools-scene.md) commands through the editor services. The 76 MCP host integration tests
passed with software Vulkan, including camera restoration and the checks on writing. G126 and G134 cover use with
a client and real project files.

## Soapstone clients

Enable [Soapstone](packages/core-soapstone.md) explicitly in Settings to let a local client navigate and edit
supported project data. The older C# startup setting alone does not grant access. The linked C# wire fixtures
and HTTP/2 checks cover the protocol. Check a client against a project copy as described in W58.

## Texture variants and undo

Changing a variant’s colours now saves both texture resolutions and the variant record together. Undo and
redo check the last values and the files again, so they leave outside edits intact. G107 covers a shared material.

## Local checks

The overlay test waits for the first editor panel to mount. The animation retarget test checks the selected preset on both runs.
The capture-mode test validates the elapsed time in the log, including runs taking ten seconds or more.
The viewport test counts the frames the browser delivers during the measured interval, even when it skips a refresh.
A Vulkan driver supplied through the environment enables the same required graphics tests as a system installation.
The timeline drag test advances animation frames until the scroll limit and checks that scrolling stops on release.
Game File Check waits for a fresh reply after a reload. The code editor checks nested folds, shortcuts and the menu
separately and verifies the document remains unchanged after each.

Editing long event scripts reuses the input size for repeated calls in a single check and preserves the
selection order when duplicating blocks. The original time limits and C# parity assertions still apply.

## Not merged

Nothing is waiting: every package that was started is merged.

## To verify by the maintainer

The lists W (on Windows, with the program), G (with real game files) and O (with the real Oodle library) are in
[to-verify](PROGRESS/to-verify.md).

## What the local checks can't show

Pull requests are checked on Linux only. The code for Windows and macOS is type-checked there, but its tests don't run, so a run of
`tauri.yml` comes before every build that the maintainer gets. Earlier runs found faults that Linux didn't show:

- names of files that differ only in case, and files that are in use or just being removed
- line endings and `\` in paths that tests compare
- the program with its window, and the C and C++ libraries built with Microsoft's compiler
- DirectX 12, WebView2 and the real Oodle library

Last run on Windows that passed: 2026-12-23, #10.

### On a Mac

First built and opened on 2026-12-25 (Apple M chip, macOS 27, by hand; no workflow does it). All tests in Rust pass, and the window opens,
closes and opens again. All editors that have a page were opened there with made-up files. Not tried: files of a game, sound, and
dragging in the real window (a test in WebKit, the engine of that window, covers the fix for it).

What differs there, for who writes tests:

- `sin`, `cos`, `atan2`, `acos` and `powf` round the last digit differently, and the NaN of 0 / 0 is positive on ARM. Fixtures from
  Linux are compared with a tolerance, or without the sign of a NaN
- Metal filters textures differently from Mesa's software card, so pictures aren't equal to the pixel
- a file that was deleted is told as created or renamed once more
- WebKit puts the focus into text fields that a pressed pointer enters

`pnpm test` has 65 failures of 1,632 there, with and without the fixes of that day. 44 press Ctrl or Home where a Mac uses Command. The other
21 were not all explained: the clipboard, Shift+F10 for a menu, and the locked pointer of the 3D view don't work in the test browser
on a Mac.

## Known and still open

| What | Where it belongs |
|---|---|
| Saving a large regulation takes 5 to 9 seconds, nearly all of it compression on one thread. Several threads would take about 2; try the result in a game first | sb-containers |
| The compression setting offers ZSTD and Kraken for Dark Souls games that can't read them, as in C# | core-project-ui |
| Params that the C# saved to `gameparam_nt.parambnd.dcx` for Duskbloods aren't picked up, and nothing says so | param-bank |
| A Windows set to Simplified Chinese (`zh-CN`) starts in English, as in C# | core-settings |
| Text typed in the field search less than 150 ms before another param is chosen may land on that param | param-ui-fields |
| When a binder is written only in part, all its models stay marked as unsaved. A reload that ends between a save's write and its note has the same effect; the contents are right | sb-edit |
| When the check for unsaved changes fails at exit, the program asks before it closes; C# closes. **For the maintainer to confirm** | core-shell-ui |
| The tooltips of Save All and Cancel in that question are missing | core-ui-kit |
| The Edit dialog of a row makes two undo steps when both ID and name change | param-ui-shell-lists |
| Selected rows that a search hides stay selected, so Delete removes them too, as in C#. The row menu shows the count | param-ui-shell-lists |
| Settings that have a page but no effect yet: project load log, fonts, Scale by DPI, locking the panels, the search field's minimise button and fixed width, title headers | core-app-host, core-ui-kit, core-shell-ui |
| Settings of the lists without effect yet: row name wrapping (on by default in C#), compact mode, table borders. Vanilla Highlight off affects the lists but not the fields | param-ui-shell-lists, param-ui-fields |
| The tooltip mode "Click on the Icon" and the Information part of the field menu are missing | param-ui-fields |
| The row name tool's page doesn't offer names from referenced rows and texts; the command `param/references/take-names` is there | param-data-transfer |
| Elden Ring, Sekiro, Armored Core VI and Nightreign need Oodle, and a Mac can't load the DLL of the game. The program looks for `liboo2coremac64`, which no game brings along | release on macOS |
| There is no `vgmstream-cli` for macOS in the repository, so sounds don't play there | sound pages, release on macOS |
| On a Mac no key opens the menu of a row: Shift+F10 does nothing there | core-ui-kit |
| The mouse in the 3D view (locked pointer, wheel) wasn't tried in the window of a Mac, though pages show a 3D view now | renderer-viewport-host |
| `vgmstream-cli.exe`, which decodes sounds, isn't in the repository (`*.exe` is ignored by git), so a build made from git can't play or export sounds. The maintainer has to add it (vgmstream r2168) | sound pages, release |
| A `doc-changed` that comes while the first request for a newly selected object is on its way may be dropped, and a link then stays at "---". Found by reading `ui/src/lib/api/resource.svelte.ts` | core-app-host |
| A save that begins and ends while the params or texts are being read goes unnoticed, and the old contents would be shown as saved. Found by reading `ed-param` `bank/loading.rs` and `ed-text` `text_core/loading.rs`; `ed-model` (`read_then`) has the way to do it | param-bank, script-text-core |
| The npm package `codemirror` is no longer imported and can go | core-code-editor |
| `modifiedfilter` and `fmg` don't work inside a mass edit | param-mass-edit-engine |
| The question on first opening a project whether to import row names is asked nowhere | core-project-ui, param-data-transfer |
| `loading_again_starts_over` in `ed-tae` failed once on a busy machine: each source was there twice. Perhaps a race between two loads of a project; nobody has looked into it | script-tae-data |
| `core-metadata-ui.spec.ts` failed twice at line 140, a new alias saved under its old name. Not seen again since #63, which may be the cure | core-metadata-ui |
