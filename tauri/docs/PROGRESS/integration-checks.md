# Editor and viewport integration checks

## Saving after Game File Check

A held save now carries its original file checks and the revision shown in the window. Ordinary saves include
their companion files. Where writing also changes editor state, Approve Retry lets the original tool perform
the whole operation. [Game File Check](../packages/core-game-read.md) describes both cases. See G147.

## Porting maps between games

[Map Port](../packages/maptools-port-core.md) stages the destination map, geometry, collision, materials,
textures, allocation manifest and report together. Compare imported objects in the Param Editor before saving.
G114 and G143 cover first and repeated imports, including edits made after a port. The package notes cover the
[legacy games](../packages/maptools-port-ds3.md) and [modern assets](../packages/maptools-port-ernr.md).

## Captures with a queued camera move

The [MCP scene tools](../packages/core-mcp-tools-scene.md) use the render thread’s latest camera. A relative
orbit starts at that camera’s focus. Capturing a paused canvas leaves its next displayed picture, camera and
connection intact. G134 compares mounted and detached captures.

## Scale Character and Model Editor selection

The Model Editor can [scale a character](../packages/visual-character-scale.md) or make a new copy. The review
includes shared behavior, attack and camera references. The editor checks animation splits before assigning
the copy an ID. G115 covers the resulting files and Param Editor history. G145 covers selecting and framing the
model and positioning dummies in two different views.

## Model snapshots and material comparisons

[Model snapshots](../packages/visual-model-snapshots.md) capture a set of models from the editor or command
line. A private scene keeps the open view’s selection and camera unchanged. The writer reserves its output and
archives earlier results. G120 covers a batch captured from game files.

## Rendering settings and map hints

The editor views honor the rendering switch. A disabled panel offers a way to turn it back on. The canvas
paces picture requests at the configured frame rate while continuing to deliver input and resize messages on
each display frame. Map hints show the current steps and respond to the two display switches. G148 covers
these changes in the running app.

## Dark Souls II generator models

The map scene resolves [enemy generators](../packages/map-ds2-generators.md) to their character models and
placements. G149 covers table edits and undo in a real project.

## Portable builds and update checks

[Portable builds](../packages/core-updater-release.md) include the desktop application, assets, MCP bridge and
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

The [Material Editor](../packages/visual-material-ui.md) batches edits and refreshes matching models after the last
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

Map [companion files](../packages/map-companion-banks.md) and [Havok files](../packages/map-havok-banks.md)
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

[GPU Crash Diagnostics](../formats/renderer-viewport-host.md) waits after each named submission when enabled
and identifies the failing step in the log. Turning the setting off releases the diagnostic wait. Closing a view
also signals its workers to stop polling without stopping the other views on the same device.

## Viewport measurements

W13 requires the desktop webview to stay visible and focused for the whole run. External browsers still
produce a diagnostic report. Frame Speed discards an orbit if the canvas cannot draw, even if the
context returns before the next frame. All 75 Chromium canvas tests passed. Hardware measurements
are pending.

## Camera movement without Pointer Lock

When the desktop webview refuses Pointer Lock, Windows reads the cursor displacement and recenters it
each frame. macOS detaches the pointer and uses WebKit's relative mouse events. The editor and Frame
Speed release the grab on focus loss, cancellation or a stalled page. Chromium checks simulated both
platforms. W20 still needs WebView2 and WKWebView checks for turning past screen edges, scaling and
pointer restoration after a drag, first-person pause or window switch.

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

## Earlier integration runs

These were development runs on different revisions. Some predate #140 through #145.

At `5285a76cf`, 119 navigation and geometry tests, 46 Model browser tests and eight Mesa scene tests passed. The [animation tests](../packages/renderer-animation.md#linux-animation-samples) match one complete C# recording on Linux.
All 44 pose and playback checks passed with both glibc 2.36 and 2.41. File lists and the world map now use one document owner each. Their component and browser workflows passed with synthetic projects.

The nine merge tools passed 89 focused Rust integration tests before #146.
The browser checks wait for panels and count the frames delivered in the measured interval.
The 13 event logic tests passed their original time limits with batched duplication and reused
input sizes. On the merge tools branch at `6d8458a51`, all 1,797 Chromium tests passed in 129
files. Linux lint and the Windows and macOS cross-checks also passed.
The Rust run on that branch had 4,200 passes, six failures and 23 ignored tests. Two Dark Souls II slope
comparisons and two animation samples passed on Debian 12. The slope checks now allow two units
in the last place. Height and mesh checks are unchanged. Fog checks distinguish Mesa versions.
Exposure settled within 0.00022 EV of the target with 510 ms between frames and redraws stopped.

Of 93 browser workflows, 91 passed on that branch. Focused reruns passed after fixing centering
on a Model bone and opening Material Search explicitly. Material, Cutscene and FX checks cover
approving a held write and repeating the save in the editor.

Browser tests cover scrolling on a timeline drag, reloading Game File Check, and using shortcuts
and nested folds without modifying the document.

## File recovery and Param tools

The [editor checks](editor-checks.md) include undo after approval. The nine merge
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
approval. The AC Assembly workflow passed with eight captures. Collision tests wait for the
four remapped faces. Grass, collision and animation work folder checks passed in Chromium.

The file checker rechecks the destination before repeating an independent save.

Text saves preserve unrelated FMGs. Repeated IDs follow full paths. Identical paths also need
the last saved bytes to match. Approve a retry and save again for those binders.
Demon's Souls saves check for independent changes to the plain binder. The Text suite passed 45 tests.

Param saves preserve changed siblings in packed and loose files. Tests cover normalization,
repairs to row sizes and loose extraction in Dark Souls II. The five Dark Souls II save checks passed.

## Merge and editor checks

Full Mod Merge compares binder headers before combining entries. The 13 focused tests passed,
including mismatched BND4 name flags and a version change in a nested BND3.

Text Merge checks that a reviewed change still points at the first matching FMG entry. The 12
focused checks include a renamed ID and removing or reordering entries with a duplicate ID.

Dark Souls III object variants track the texture member inside each binder. All 14 variant
checks passed, including repeated file IDs, external edits, reopening a shifted set and undo.

The Model Browser can open an asset by its literal name, including names that look like
filter expressions. All 20 list checks passed. The browser test filters the list, opens the
asset, checks the mesh tree and waits for a rendered picture in Chromium and WebKit.

Model Contents honors the configured Apply to All key while clicking an eye. The tree also
handles Space. Tests check that releasing the key or switching windows ends the gesture.

Frame Speed checks scene uploads and the dimensions, format and order of displayed frames.
The upload test and 22 measurement checks passed locally. W13 still needs timing on a physical GPU.

Closing a viewport releases its canvas and GPU resources. Visible siblings redraw from their
existing textures. All 23 focused canvas checks passed in Chromium and WebKit on Linux.

The button and editor tests cover delayed clicks after dragging in WebKit and disposing
an editor’s worker after editing a field. All 23 focused tests passed in both browsers.

The combined run found five fixture issues. Focused reruns passed 5 Lua battle tests,
11 map link tests, 7 collision world tests, the first-person walk and 15 asset transfers.
The walk uses the recorded binder version. The piece picker includes the game dictionary.

Backup cleanup checks the reviewed folders and file versions again. A changed save stays
intact when confirmed. The 31 project model tests include four new cleanup regressions.
The focused unit test checks for a replacement after reading the reviewed file.

Resource progress updates stop when a viewport closes. A status check under a project lock
borrows the viewport. The two regressions passed. The viewport host ran 17 tests and 30
filtered processes with joins at shutdown. The current resource and viewport suites passed 46 tests.

Light Shell rechecks the selected texture against both archive files. Seven tests passed,
including a changed cached pair, a misleading extension and unsaved texture edits.

Full Mod Merge identifies source folders by their filesystem identities. Tests cover inputs
whose names differ only by case, links to an existing source and shared regulation files.
All 15 Full Mod checks and 7 Param merge checks passed in focused runs.

Param and Full Mod Merge check the original regulation again before export. A change to an
unopened member or a field under the same version requires a fresh review.

Collision creation checks the target member and compendium before overwriting. The 16 Havok
bank tests and 15 collision tests passed, including a new preview after an external edit.

First-person picking releases the mouse if the map stops loading collisions. Cancel stays
available while a build runs. The six focused Rust tests and the browser control test passed.

The Time Act command test now restores a closed tab. It checks the reused slot and the
active animation. All 33 Time Act editing tests passed.

Backup searches can be cancelled. Changing either saved folder invalidates the search
and its confirmation. The UI tests include a path change with the same project ID.

A new desktop page retires the previous page’s viewports. Recording saves follow the
interactive panel across reloads. A detached capture leaves a recovered take alone.
The last retired map panel releases its pending placement.

First Person shows the C# waiting instruction during a collision build. The browser test
checks the instruction and the Cancel button while picking.
