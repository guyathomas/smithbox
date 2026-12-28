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

## Saving after Game File Check

A held save now carries its original file checks and the revision shown in the window. Ordinary saves include
their companion files. Where writing also changes editor state, Approve Retry lets the original tool perform
the whole operation. [Game File Check](packages/core-game-read.md) describes both cases. See G147.

## Porting maps between games

[Map Port](packages/maptools-port-core.md) stages the destination map, geometry, collision, materials,
textures, allocation manifest and report together. Compare imported objects in the Param Editor before saving.
G114 and G143 cover first and repeated imports, including edits made after a port. The package notes cover the
[legacy games](packages/maptools-port-ds3.md) and [modern assets](packages/maptools-port-ernr.md).

## Captures with a queued camera move

The [MCP scene tools](packages/core-mcp-tools-scene.md) use the render thread’s latest camera. A relative
orbit starts at that camera’s focus. Capturing a paused canvas leaves its next displayed picture, camera and
connection intact. G134 compares mounted and detached captures.

## Scale Character and Model Editor selection

The Model Editor can [scale a character](packages/visual-character-scale.md) or make a new copy. The review
includes shared behavior, attack and camera references. The editor checks animation splits before assigning
the copy an ID. G115 covers the resulting files and Param Editor history. G145 covers selecting and framing the
model and positioning dummies in two different views.

## Model snapshots and material comparisons

[Model snapshots](packages/visual-model-snapshots.md) capture a set of models from the editor or command
line. A private scene keeps the open view’s selection and camera unchanged. The writer reserves its output and
archives earlier results. G120 covers a batch captured from game files.

## Rendering settings and map hints

The editor views honor the rendering switch. A disabled panel offers a way to turn it back on. The canvas
paces picture requests at the configured frame rate while continuing to deliver input and resize messages on
each display frame. Map hints show the current steps and respond to the two display switches. G148 covers
these changes in the running app.

## Dark Souls II generator models

The map scene resolves [enemy generators](packages/map-ds2-generators.md) to their character models and
placements. G149 covers table edits and undo in a real project.

## Portable builds and update checks

[Portable builds](packages/core-updater-release.md) include the desktop application, assets, MCP bridge and
audio decoder. Help checks for a compatible release, verifies its digest and installs into a new folder beside
the current one. W56 covers installation, playback and client checks on each host. Publication is a separate step.

## Dependency checks

Eight more crates now report unused dependencies. Their manifests drop the temporary allowances, remove
the unused entries and keep test-only dependencies with the tests.

## Map creation and visibility settings

Create restores the last Part, Region, Event or Light category. Options that belong to a companion file stay
local to the map. The Visibility panel restores the tag and saves the chosen direction without changing
visibility on open. All 17 panel tests passed in Chromium. G150 covers reopening the tools on different maps.

## Texture container aliases

The Texture Editor offers alias truncation in the container list and displays the full name on hover when a
shortened alias does not fit. All 23 Texture Editor panel tests passed in Chromium. G151 covers a narrow list.

## Material live preview

The [Material Editor](packages/visual-material-ui.md) batches edits and refreshes matching models after the last
edit settles. With Live Preview off, a successful save publishes the changes. Unsaved models are excluded from
the disk reload. G152 checks the result in open map and model views.

## EDGE framing in Model Properties

The eye beside an EDGE entry selects the corresponding points and frames them in the current view.
The command checks that the list and selection still match the displayed row. G153 covers using the shortcut
from another view. The generated character scale types include the field descriptions from Rust.

## List and world map saves

List files compare the last loaded or saved bytes with the current file before publication. The world map
editor keeps its reviewed target through the final write. G154 covers concurrent changes in another program.

## Companion files, collision and navigation

Map [companion files](packages/map-companion-banks.md) and [Havok files](packages/map-havok-banks.md)
check the contents of edited members and keep unrelated changes when updating a binder. Undo checks
the identity of a newly created file before backing it up. G155 covers loose files and split binders.

## Jump from a param row

Projectiles, spells, faces and a character's referenced face can be opened from the Param Editor's Jump
menu. Each enabled editor supplies its destinations. The menu checks the row again before navigating.
All 33 Param list tests passed in Chromium. See G156 for the checks with real files.

## Map placement and wall painting

Each map view draws the optional placement orb at the camera's placement distance. The wall painting
cursor uses the configured hover color. G157 covers camera movement and captures without helpers.

## GPU Crash Diagnostics

[GPU Crash Diagnostics](formats/renderer-viewport-host.md) waits after each named submission when enabled
and identifies the failing step in the log. Turning the setting off releases the diagnostic wait. Closing a view
also signals its workers to stop polling without stopping the other views on the same device.

## Viewport measurements

W13 requires the desktop webview to stay visible and focused for the whole run. External browsers still
produce a diagnostic report. The 73 focused Chromium tests passed. Hardware measurements are pending.

## Recover after saving only part of a map

A save records each completed write to a loose collision or navigation file. If another program changes
a later file, undo can back up the new files owned by the edit and restore a changed binder. The other
program's files stay untouched. See G158 for the project-copy check.

## Map collision layers

The map viewport lists the collision layers supported by the game. Changing layers also updates the
preferred collision detail level for the Model Editor. All 16 viewport filter checks passed in Chromium.
See G159 for a check across games.

## Follow a link into a map

Opening a map object from another editor brings the owning view forward. The contents list clears a
blocking filter, scrolls to the object and frames it in the focused viewport. A newer selection cancels
a pending link. Chromium covered a filtered, offscreen destination. See G160 for checks across views.

## Camera movement and shortcuts

Holding the camera look button reserves keystrokes for movement. This keeps Ctrl+S and Ctrl+D from
saving a project or duplicating objects during slow movement. The 29 Chromium input and viewport
checks include the fallback when pointer lock fails. See G161.

## Time Act markers and labels

The Time Act viewport offers the node and dummy controls. Changing marker sizes applies at the next
draw while retaining camera position, playback and crossfades. Labels follow the full scale range in
both Model and Time Act. See G162.

## Return to the active Time Act source

Following an animation link brings the view that owns its source forward and preserves the file in
the other view. Map and Time Act use the same dock focus helper. A browser check exercises the
two-view case. See G163.

## Keep the clicked Param row

When multiple rows share a numeric ID, the Jump menu uses the exact row selected in Param. The receiving
editor rechecks the link under the project lock. A link to the playing projectile returns the dropdown
to its table without interrupting playback. Older links that only specify a numeric ID still work.
See G156. The 33 Param and four Projectile browser checks passed.

## Long texture aliases

With truncation off, a long alias follows the general word wrap setting and the container list adjusts
the positions of the following rows. The 23 Chromium checks include toggling the preference. See G151.

## Map search results

A jump to a live map result keeps the selected object even when a second object has the same name.
Results from closed maps still support lookup by name. See G164.

## Reveal linked model elements

Model links expand folded parents and reveal the requested node, dummy or material in the contents
list. See G165 for a check with a long model hierarchy.

## Following an editor link across views

Map, Time Act and Model use one check for the original project, open tabs and current selection.
If any of them changes while the editor is locating a row, the old link cannot take focus back.

## Create a map object from the keyboard

The creation shortcut uses the current view's active or chosen map. A named button can create the first
subtype. The shortcut needs a deliberate subtype choice or a previous creation. Light stays selected
on a map with no light file, and multiple light files require an explicit choice. See G166.

## Light Shell instructions

The help button now hides and reveals the instructions, including when no map is loaded. Reopening
the tool restores the choice from the map settings. See G168.

## Word wrap in editor lists

Long names follow the corresponding setting for map names, model sources or general aliases.
In Map Contents, a map name and an object alias can wrap independently. The two Time Act list
menus share the Model Editor preference. Truncation still takes precedence. See G167.

## Active map

The viewport identifies the destination for new objects with its map ID and localized alias. The existing
indicator switch hides both. See G169.

## Restoring extra views

Restoring extra slots in a saved layout preserves the active view and any pending navigation when
entering Map, Model or Time Act. Opening a view by hand still activates it. See G170.

## Bone and dummy label colors

Model and Time Act use each marker's kind to apply the corresponding label color. A numeric bone
name stays a bone label. See G171.

## Dark Souls II generator fixtures

The viewport tests now load the C# fixture bytes under the game directory with the MSB in the
project. The helper preserves the original regulation file without adding a second compression wrapper.

## Editor links while tabs load

A link waits for both the requested view and its selection. A later selection,
project switch or visit to Settings cancels a pending request. See G172 and G173.

## Collision and rig colors during edits

Map collision batches remember which layer supplies their color. The hit filter and
painted faces retain their own colors. Changes to collision and marker settings apply
to the current scene and sculpting previews. See G174 and G175.

## Safety checks for Full Mod Merge

Full Mod Merge verifies the output tree after its source checks, including the
number and identity of the staged files. It leaves changed files in place when it
cancels a merge. The 15 focused publication tests passed on Linux on both the
workspace volume and tmpfs. W53 includes an interrupted build. Native Windows
and macOS filesystem behavior still needs checking.

## Param merge export confirmations

Confirmation covers the reviewed file and merge plan. A different destination,
changed output file or revised resolution needs a new review. Exporting over an
input is refused. W45 includes a replacement during the dialog. Six focused
merge tests and six Chromium tests passed in isolation.

## File dictionary warnings in the shell

In a debug build, the archive reader reports missing and duplicate file names with
counts and examples. The log preference hides dictionary warnings in the status
line and Error Log. Turning it off restores the messages. Archive errors stay
visible. The focused Rust test and 38 browser tests passed. See G176.

## Model selections during binder loading

A model request stays active while the file list is being read. A stale callback
cannot consume a later choice or select a node on the previous model. A cancelled
or failed request can be retried. See G177.

## FaceGen lists after navigation

A selection or deletion from an older face list cannot change a second table that
has just become active, even when both use the same numeric IDs. See G178.

## Jumps between Projectile and Param

The browser test now checks both rows with ID 100. The first is selected and
the second remains unselected after opening Param. The Projectile and FaceGen
workflows passed with the headless backend on Linux. See G179.

## Project replies after close and reload

A reply to an older project selection is ignored if that project has closed,
is loading again, or has been replaced. All 40 shell tests passed, including
these three cases. See G180.

## The GPARAM member being saved

An opened lighting file remembers its binder member. A missing or ambiguous
member stops a save, including when a text file has the same stem. The legacy
fallback still opens a readable GPARAM. See W46.

## Additional material binder entries

An extra occurrence of an untouched name remains in place. A new conflicting
material, partial removal or external change to an edited entry stops the save.
All 11 merge tests and 17 save tests passed in the focused run. See W47.

## Talk-script saves

ESD checks the complete set of scripts from the last successful load or save.
A new non-script member is kept. External script changes leave the file untouched
and the edit available to retry. All 16 merge tests passed in isolation. See W49.

## Changes during GPARAM encoding

The editor reviews the destination before reading the latest binder and checks
it again before publication. A conflicting write leaves the lighting edit pending
and a retry includes the latest unrelated members. See W46.

## Changes during ESD encoding

The editor checks the destination throughout a binder rebuild or loose script
save. A new script must still have an unused destination at publication.
W49 covers saving after another program changes the project file.

## Material binder writes

Material saves review the destination before reading its members and check it again
before publication. If a second writer gets there first, retrying keeps their
untouched entries. All 12 merge tests and 17 saving tests passed. See W47.

## Script binder IDs after save

The ESD Editor reads the encoded binder before recording its new script set.
This accounts for binders that omit numeric IDs. For W49, add and undo a script
in a binder without IDs, saving after each step.

## Script deletions and reverts

Deleting or reverting a project script checks the whole file before moving it to
backup. Unopened binders can still be removed without parsing. For W49, replace a
project file after marking it for removal and check that the new copy survives.

## Script name encoding

If a binder cannot store a name exactly, the ESD Editor keeps the edits open.
For W49, try names containing characters absent from Shift-JIS in a non-Unicode
binder. Check that no entry is renamed or combined on disk.

## Resource destinations in FX Merge

The editor compares pending resource names and bytes to the binder it opened.
It refuses a changed or ambiguous destination before replacing entries. W51
includes a competing resource added from another program.

## Loading Param rows from Projectile

The row count can arrive before the first page. The browser test waits for the
specific row and selection before inspecting the second occurrence. Both repeat
runs passed with all selection checks enabled. See G179.

## Talk script encoding fixture

The non-Unicode binder test now starts with a game directory like a new
project. All 18 ESD merge tests passed with the corrected fixture.

## Comment file conflicts in ESD

Edit a comment, then replace the file outside Smithbox before saving. The
external copy should survive both a change and a removal. Restore the
original and retry. Distinct damaged files keep separate recovery copies.
Three regression cases reproduced the earlier losses and passed after the fix.

## FX changes during publication

During W51 replace an FX binder after its entries have been read. The save
should stop with the import still pending. If the project has compressed and
plain copies, check that a mismatch leaves both untouched. Eleven saving
and four merge cases passed.

## Event script destinations

An event script save checks the bytes loaded from a loose file or DS2
regulation. A changed or ambiguous destination keeps the edit pending.
Twelve merge and seven core cases passed. See W48.

## Behavior graph destinations

Refreshing a binder keeps the original version of an open graph for the
next save check. Eleven merge tests passed, including retry after an external
change, undo after saving and reading the merged graph again. See W52.

## Time Act merge destinations

A merge records the time acts, animation clips and split copies it reviewed.
After a partial save, a retry checks the new versions of the files that were
saved. Twelve merge and nine save cases passed. See W50.

## Duplicate DS2 event names

For W48 include the same script name in different folders of an existing
regulation. The first stays selected, as in C#. Reordering those entries
before saving must produce a conflict. Five regulation cases passed.

## Time Act saves during an external change

Time Act checks the binder before publishing it. When a different program adds
an entry, the save stops. A retry keeps the new member. The 13 focused merge
tests passed, including this case. See W50.

## Newly available FX binders

The first successful read of a previously missing binder records its resources.
Only imports reviewed after that read can use those destinations. Six focused
cases passed. See W51.

## ESD recovery copies

A link to the original damaged file cannot preserve its contents. The editor
keeps the edit available until an independent backup can be made. The regression
failed before this change and passed with the other four comment cases.

## Time Act copies across tabs

A delayed copy completes without redirecting a different selection. A new link
can retry a read while the displayed source stays the same. Seven edit tests,
three command tests and 21 Chromium tests passed. See G181 and G182.

## Merge panel guidance

The file merge tools describe conflicts, choices and empty reviews in terms
of the items being edited. Text Merge keeps its instructions for FMG files.
Thirteen tests across seven browser suites passed.

## Merging folders in the Project Editor

Project Merge shows the name of the project being opened. In Chromium two
source folders shared a conflicting file. The output kept the chosen version
and both unique files. The report recorded the choice and both sources stayed
unchanged. The two panel tests also passed. See W53.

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
