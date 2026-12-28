# Editor integration notes

These notes supplement the [package status](../PROGRESS.md). The numbered checks are in
[editor checks](editor-checks.md) and the [platform and game checks](to-verify.md).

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
review before releasing. See [Project Release](../packages/core-project-release.md) and W61.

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
depth, fog, lighting and rendered effect fixtures. The [editor checks](editor-checks.md) cover game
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

In DS3 and Bloodborne, Map Properties can add a [light atlas entry](../packages/map-lighting.md) from a matching texture
and reveal it in Map Contents. It checks the selected model, region and texture again before applying. The four picker
tests passed in Chromium. See G144 for checks with two bakes.

## Effect and animation playback

The FX viewport menu and preview controls share playback state. Switching animations, scrubbing during preparation and
retrying an unavailable clip keep the requested position consistent with the active clip.

## Animation and Behavior viewports

[Animation](../packages/havok-anim-viewport.md) draws the character, skeleton and comparison pose. The
[Behavior viewer](../packages/havok-behavior-viewer.md) resolves a selected generator to a playable character clip.
An external collision save invalidates a pending binder load. Compare both editors on the same character in G129.

## GPARAM preview

[Viewport Preview](../packages/script-gparam-viewport.md) shows a map with the edited lighting and weather before saving.
Use G132 to compare values at different times of day and verify capture and undo.

## Projectile Editor

The [Projectile Editor](../packages/visual-projectile-ui.md) edits the selected projectile or spell and previews its
trajectory, trail and impact. G121 covers live changes to effects and Param rows.

## FaceGen viewport

Each [FaceGen view](../packages/visual-facegen-viewport.md) keeps its own character resources for sculpting, coloring,
outfits and turntable controls. G123 checks that other views stay unchanged.

## Time Act playback and Combo Builder

[Time Act playback](../packages/script-tae-playback.md) follows the linked pose and event windows during playback and
scrubbing. [Combo Builder](../packages/script-tae-effects-combo.md) plays transitions with effects, sound and projectiles.
Compare an individual clip and a chained attack using G125 and G128.

## Lua battle simulation

The [battle simulator](../packages/script-lua-viewport.md) reads an edited goal and displays character, target, movement
and attack state. G130 covers changes to the active goal and scene.

## Developer panel

[Developer tools](../packages/havok-dev-tools.md) are available in Projects when enabled in Settings. G131 covers
creating output, checking the sources and retrying with an occupied destination.

## MCP tools for editors

The MCP host exposes [data](../packages/core-mcp-tools-data.md), [script](../packages/core-mcp-tools-scripts.md) and
[scene](../packages/core-mcp-tools-scene.md) commands through the editor services. The 76 MCP host integration tests
passed with software Vulkan, including camera restoration and the checks on writing. G126 and G134 cover use with
a client and real project files.

## Soapstone clients

Enable [Soapstone](../packages/core-soapstone.md) explicitly in Settings to let a local client navigate and edit
supported project data. The older C# startup setting alone does not grant access. The linked C# wire fixtures
and HTTP/2 checks cover the protocol. Check a client against a project copy as described in W58.

## Texture variants and undo

Changing a variant’s colours now saves both texture resolutions and the variant record together. Undo and
redo check the last values and the files again, so they leave outside edits intact. G107 covers a shared material.
