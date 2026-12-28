# Progress

What is done, what is being worked on and what comes next. Every pull request of the rewrite updates this file, so main always
says where the work is. The order and content of the packages is in [waves.md](waves.md) and [packages.tsv](packages.tsv);
how to continue the work is in [HANDOVER.md](HANDOVER.md).

**Current progress**

This revision includes implementations for 256 of 262 packages. Native and installed-game checks are tracked separately.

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
| 5 | Everything with a viewport, map and model tools | 36 of 36 | |
| 6 | Merges, running game, servers, game ports, release | 19 of 25 | |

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

## Editor integration

The [integration notes](PROGRESS/port-notes.md) cover project loading and saves, editor and viewport changes,
the MCP bridge and Soapstone. [Editor checks](PROGRESS/editor-checks.md) list steps to try with game files.

The [editor and viewport checks](PROGRESS/integration-checks.md) cover saving, merging, rendering and navigation.

## Saving new and restored Havok files

For W52 open a file while its binder is being saved. Confirm you can keep editing it. Undo a deletion
that removed a project override and compare it with the base game. A competing member with a reserved
ID or name should stop an insertion. Earlier integration notes are in the linked checks above.

## Checking the Behavior destination before saving

For W52 change the binder externally while a save is waiting for Game File Check.
Confirm that Smithbox leaves the external edit in place and the graph pending.

## Opening duplicate graph names during a save

With duplicate Havok names, delete the first member and open the second one while saving.
Check that the surviving graph stays editable. A focused Rust test covers this sequence.

## Behavior merge references

For W52 merge two states that use transitions and variables, then close and reopen the project.
Check the destination of each transition and the variables used in bindings.

## Copy As in GPARAM

For W46 save a loose GPARAM and a legacy binder, then repeat with an external change.
A new file created by another program after Copy As opens must survive the copy attempt.

## Event scripts and comment backups

For W48 change an event or its comments while saving. Check that an external event edit blocks
the save. Each replaced comment revision must remain available in an independent backup.

## Empty entries in animation binders

For W50 add a time act to an empty binder entry with its expected full name and ID. Emptying
an existing time act from outside the editor should still cause a conflict when saving.

## Merge help and project readiness

The options help describes the current editor. Full Mod Merge waits for the editor list to arrive
before reporting a disabled Param Editor. Check the loading message while switching projects.

## Browser checks for W45 to W53

All nine workflows passed together in Chromium with the headless host. The tests cover reviewing and
applying changes, cancelling and confirming Param export replacement, undoing a talk script merge,
undoing and redoing a Behavior merge before saving, and publishing a full mod in a separate folder.

## Recovering a Behavior graph

When an edited graph and a newer sibling share a binder, the separate recovery copy keeps both.
Check W52 with two graphs in the same file. Missing, renamed or ambiguous entries should stop recovery.

## Conflicts in a Havok file list

Check W52 with an unopened entry. Inserting a duplicate should stop a pending deletion. Reassigning
an ID to match a pending insertion should also stop the save. The 35 bank and 16 merge tests passed.

## Protecting a backup during replacement

Every save retry checks that the independent backup survives. A filesystem with coarse timestamps
also needs a content check. All 51 VFS tests passed.

## Recovery folders

Recovery writes new files into a separate folder and uses the fallback when the project has moved.
A pending deletion stays on the list of unrecovered changes. See G183.

## GPARAM recovery

For W46 edit one GPARAM and then move the loose file or change a binder member. A recovery copy
can keep the edit. A missing binder member or a change of identity should stop it.

## Material recovery

For W47 edit a material, then select an unchanged sibling with forced saving enabled. Recovery must
retain newer values in that sibling. Ambiguous names and damaged files still block it.

## Time Act recovery

Check W50 with a split clip. Recovery can replace a payload in a separate copy when the name and ID
still match. Both original binders stay in place. All 16 merge cases passed.

## Event script recovery

W48 covers loose events and DS2 regulations. A pending comment stays listed even when the event was
saved. Removing the last comment writes an empty object in the recovery folder.

## Event script status and regulation backups

The event file list and file queries use the same unsaved mark as the close dialog. A backup of an
encrypted DS2 regulation must remain independent until the new regulation has been written.

## FX resource recovery

For W51 change a resource in a binder externally. Recovery can write a separate copy of a change
to the same resource. Renamed or repeated members should stop it.

## Native Demon’s Souls FX binders

Try W51 with a raw BND3 or BND4 under a compressed filename. A checked save keeps the plain
companion in sync. An independent project copy must block a conflicting save.

## Undo and recovery in Talk Script

For G184, try undoing a script edit after another program changes the same binder. Check the
saved contents, comment markers and the list of unsaved files. All 41 bank tests passed.

## Map and Param recovery

Use G185 to check which files the recovery folder contains. The map generator and Param tests
covered mixed sets of edited and untouched files, including retries after a failed save.

## Havok changes to unopened files

Check G186 and try undoing an insertion after another editor changes it. The 40 bank tests include
a C# comparison, conflicting renames and retries with unchanged data.

## Effect binder mirrors

For G188, keep matching raw and compressed files. Check both after recovery, including a native
DS2 binder stored under a DCX name. An independent copy should block an ordinary save.

## Lua script saves

Use G187 to check file creation, external changes and deletions. All 17 Lua editor tests passed.
The recovery fixture checks both a new external script and an updated sibling.

## Time Act imports and duplicates

For W50, change the target slot after importing an animation, then try a duplicate and a bake.
Check that each operation stops on conflict and keeps the unsaved edit.

## Cutscene removal during recovery

Try deleting one cutscene and editing a second. Recovery should keep the edit and report the
pending removal. Four focused cases passed, including a comparison with C#.

## Model save and recovery

A missing edited CLM2 must leave its model unsaved even if the C# editor skipped it. All seven
bank cases passed, including the byte comparisons for all eleven game fixture sets.

## Restoring project files together

Try restoring a set of files after one changes or disappears. All 55 file system checks passed,
including backups of the originals and refusal during redirected recovery.

## Sound recovery and incomplete banks

Check recovery of a modified bank and an external stream. If an edited WEM has no matching file,
its unsaved marker should remain. Five focused cases passed.

## Animation recovery from the work folder

Recover a project with two clips and edit only one of them. The 13 editing tests include reopening
both clips without the original work folder and reporting an unreadable entry.

## Camera and clip saves

Change a camera file during a cutscene save and check that the binder stays unchanged. Preserve
outside edits to unrelated Havok clips. All ten focused checks passed with the fixture math library.

## Recovering scripts with a reused name

Delete a script, save a replacement under the same name, then undo the changes. Recovery
retains the restored script. The ESD project fixture and the Lua editor checks cover normal saves
and recovery. G194 and G195 also cover the earlier changes to recovery across editors.

## Project categories for params

Create, edit and remove a category, then reopen the project. The editor reads individual files
and can import the C# single-file export. Restoring defaults backs up the project files. See G189.

## Saved groups of param pins

Save named groups of params, rows or fields. Preview one before loading or replacing it.
Check that only the chosen kind changes. The JSON and folder names follow C#. See G190.

## Selection in filtered lists

A param can appear in multiple categories. Its menu and marks refer to the same document.
Switch categories and use arrow keys from a repeated entry. With several rows selected,
check the hidden count and narrow the selection with and without a separate pinned list. See G191.

## Language at first launch

On a new setup, check Simplified Chinese and English locales. A language already chosen
in preferences takes precedence over the system setting. See G192.

## Saved compression settings across games

An override chosen on a compatible game remains in preferences when switching to another game.
Where unsupported, Smithbox uses the original file compression. Test G193 and G51 separately.
The Game File Check fixture now starts with a deliberately incompatible file.

## Projectile editor browser test

The projectile navigation test now follows the repository formatter. Its workflow is unchanged.

## Param browser test types

All 37 Param list browser tests passed, including a change of membership with an unchanged
search count. The UI build, formatter and type check passed after the fixture update.

## Texture binders and external edits

A split binder can be saved when both project files are available. If only one is present,
restore the other before retrying. If both disappear, the editor uses the project header,
member IDs and compression. It refuses a stale reconstruction. Check both halves in G196.

## Layout recovery

Move an edited layout binder aside. Check that saving twice retains the project IDs and the
other members of the last saved binder. A duplicate ID or an ambiguous name should be reported.
See G196.

## Idle redraw while adapting exposure

The renderer test checks that a change in scene brightness keeps requesting frames until exposure
settles. It measures the change on each draw so slow software rendering can reach the target in fewer frames.
Both the exposure test and the eight-sample temporal history test passed on lavapipe.

## Category translations

Editing a display name retains the other entries, including repeated languages and additional fields.
All 26 list and category tests passed with the updated bindings.

## Row actions in multiple Param views

Selection changes rebuild search results even inside a semijoin. Edits to a referenced param also
refresh other views of the same project. A row drag belongs to the view that started it. The browser
checks cover saved pins, duplicate category entries and filtered selections. See W62 and W63.

## Moving effect nodes

The drag source includes its tree and effect. A drop after switching effects or onto another view
leaves both trees unchanged. All 18 FX tree tests passed in Chromium.

## Checking the installer’s working folder

The installer reads the manifest from the verified archive. It compares written bytes with files on
disk and checks for additions, replacements and cancellation before publishing. The staged file tests
and the distribution tests passed, including changes made while a file was being written.

## Camera movement after a denied Pointer Lock

On Windows and macOS a focused desktop viewport can capture movement when the browser denies
Pointer Lock. The app and Frame Speed release it on focus loss, close or a stalled webview.
Chromium passed 39 focused tests. W20 covers physical pointer movement and scaling.

## Incomplete Frame Speed runs

Frame Speed rejects a run if a drawing context cannot be created or is lost during the orbit.
All 75 canvas tests passed in Chromium. The W13 decision still needs a focused desktop measurement
on physical hardware.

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

## Still to integrate

Five Windows reloaders remain unavailable. A native surface depends on the hardware measurements in W13.
Windows live reloads remain unavailable. The decision on a native viewport depends on W13.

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
