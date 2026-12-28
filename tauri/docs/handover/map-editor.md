# Handover: maps and the Map Editor's backend

Written on 2026-12-23 for an agent that knows nothing of the sessions before. What the C# does is in `map-map.md` and `map-map-2.md`;
the design that all editors share is in `architecture.md`.

## State

| Package | Where | State |
|---|---|---|
| map-read, map-meta | `crates/sb-maps` (`read`, `meta`) | merged, #17. Reads and writes the maps of every game; the meaning of their fields, names, groups |
| map-query-core | `crates/sb-maps` (`query_core`) | merged, #33. Map search and mass edit over all maps of a project |
| Fields of the files beside a map | `map_fields.rs` in sb-assets, sb-mapfiles and sb-nav | merged, #44. Lights, atlases, probes, walls, limits, fog, nav meshes by C# field name |
| Fog properties with the fields of C# | `crates/sb-mapfiles/src/fvb.rs` | merged, #59 |
| map-session | `crates/ed-map/src/session` | merged, #67. Open maps, views, selection, loading, saving, closing, lights |
| map-entities | `crates/ed-map/src/entities` | merged, #67. Where objects are, what they are called, who refers to whom |
| map-actions | `crates/ed-map/src/actions` | merged, #77. The steps that edit maps |
| map-placement-rules | `crates/ed-map/src/placement_rules` | merged, #96. Where maps and what is in them are put. [Its own page](../packages/map-placement-rules.md) |
| map-check-search | `crates/ed-map/src/check_search` | merged, #97. The check before a save, the game's maps to compare with, search. [Its own page](../packages/map-check-search.md) |
| map-havok-banks | `crates/ed-map/src/havok_banks` | merged, #98. Collision and nav mesh files, and the NVA files that place them. [Its own page](../packages/map-havok-banks.md) |
| map-ds2-generators | `crates/ed-map/src/generators` | merged, #99. Generators, events and object instances of Dark Souls II. [Its own page](../packages/map-ds2-generators.md) |
| havok-break-data | `crates/ed-map/src/break_data` | What the objects of a map break into. [Its own page](../packages/havok-break-data.md) |
| map-companion-banks | `crates/ed-map/src/companion_banks` | The other files of a map: invade points, fog volumes, walls, light, older nav meshes. [Its own page](../packages/map-companion-banks.md) |
| map-shell-ui, map-list-ui, map-content-ui | `crates/ed-map/src/page`, `ui/src/editors/map` | The list of maps, the contents, the check before a save. [Their own page](../packages/map-page.md) |
| map-properties-ui | `crates/ed-map/src/props`, `ui/src/editors/map/ui` | The properties of an object and what it is connected to. [Its own page](../packages/map-properties-ui.md) |
| map-data-ui | `crates/ed-map/src/page/data`, `ui/src/editors/map/ui/data` | The entries of a type as a table. [Its own page](../packages/map-data-ui.md) |
| maptools-query-massedit | `crates/ed-maptools/src/query`, `ui/src/editors/map/query` | Search and Mass Edit. [Its own page](../packages/maptools-query-massedit.md) |
| maptools-actions-selection | `crates/ed-maptools/src/selection`, `ui/src/editors/map/selection` | Selection, Selection Groups, Adjust to Grid. [Its own page](../packages/maptools-actions-selection.md) |
| maptools-list-files | `crates/ed-maptools/src/list_files`, `ui/src/editors/map/list-files` | Load lists, entry file lists, part tokens, AI threads. [Its own page](../packages/maptools-list-files.md) |
| maptools-obj-export | `crates/ed-maptools/src/obj_export`, `ui/src/editors/map/obj-export` | Selected parts as an OBJ with textures. [Its own page](../packages/maptools-obj-export.md) |
| maptools-asset-transfer | `crates/ed-maptools/src/asset_transfer`, `ui/src/editors/map/asset-transfer` | Parts, map piece models and textures from another map. [Its own page](../packages/maptools-asset-transfer.md) |
| maptools-collision-world | `crates/ed-maptools/src/collision_world` | The collision of the open maps to walk on. [Its own page](../packages/maptools-collision-world.md) |
| maptools-world-map | `crates/ed-maptools/src/world_map`, `ui/src/editors/map/world-map` | The world map with its maps, and painting map information. [Its own page](../packages/maptools-world-map.md) |
| map-scene | `crates/ed-map/src/scene`, `ui/src/editors/map/scene` | The maps in 3D. [Its own page](../packages/map-scene.md) |
| map-scene-dressing | `crates/ed-map/src/dressing`, `src/scene/dress.rs` | Grass, walls, ledges and fog in it, and hiding types of regions. [Its own page](../packages/map-scene-dressing.md) |
| map-lighting | `crates/ed-map/src/lighting`, `src/scene/light.rs` | The light of maps in Game mode. [Its own page](../packages/map-lighting.md) |

A second agent checked those up to map-actions against the C#. Commands and types are in `ui/src/bindings/ed-map/`.
`packages.tsv` has the next ones: what else the 3D view shows, and the map tools.

## map-actions

A second agent read duplicate, paste, move, delete, rename, order, class, replicate, random values, IDs, names and light atlas entries against the C#
action classes, and found no difference that isn't named here or in the code. It read `fields.rs`, `add.rs`, `new_atlas_entry.rs`, `transforms.rs` and
`places.rs` only where the others use them, and ran no random comparison of its own with the C#.

Community names and groups of the user are written with the map that they are of (`actions/lists.rs`), in the same save. They are taken
back when the map is closed without saving. The C# writes them at once.

What is there:
- `MapStep`, one undoable edit. The functions of `ed_map::actions` read the project, change nothing and give a step; `run` does it.
- Fields: set, live edits, items of lists, copying arrays, draw and display groups.
- Objects: create, delete, duplicate, replicate in patterns, move to another map, reorder, change class, copy and paste, also back into
  the source maps.
- Names: rename one, several, or after the model. References, community names, groups of the user and light atlas entries follow.
- Places: transforms, saved values, moving to a point, keeping the place in the world, random turns and scramble.
- Free entity IDs and instance IDs, entries in light atlases, names and references of prefab entries.
- Commands `map/object/*`, `map/field/*` and `map/light-atlas/*`.

**Left out**
- Moving, duplicating or deleting entries inside others (`EntityData::Inside`), and duplicating an object with children. They answer
  `Unsupported`.
- `PropertyEdit::Revert` needs the vanilla value from the caller. `EntityRenameAction.ApplyMapObjectNames` isn't ported.
- Creating a light with the command: `add` and `create` need the node of its light file.
- Navigation data, wall paint and edges belong to later packages.

**What others have to know**
- Call `project.take_back()` before making a step. The commands do.
- Setting `Name` as a field leaves references behind, like C#. Use `rename`; the setting is `MapEditor_Properties_Enable_Referenced_Rename`.
- `map/object/broken-references` gives the text of the question before a delete or a move, or null.
- The viewport passes the placement orb as `at`. The scramble tool is `Scramble::apply` with `set_transforms(.., true)`.
- `follow_names` of #67 is gone there, because `rename` does it. `map/object/references` became `map/entities/uses`.

**Traps**
- Undo takes the last change back first, unlike C#. `undo-order.md` says why. Results after undo differ from the C# on purpose.
- Replicate has no Sphere and Box: they make nothing in the C#.
- A step after which nothing could refer to an object any more is refused, also a reorder of events with equal names in the newer games.
- For entries outside a map (`rename_entry` and its like) the game isn't known, so they count names as in the older games.
- Exact floats were compared on Linux only.

## Before you build on it

**Files beside the MSB.** Only the MSB and the lights (BTL) are loaded. Each other kind of file needs a `MapBank`, registered once per
`FileKind`: AIP, MPW, FVB, irradiance volumes, MSLD, BTAB, BTPB, ACB, NVA, NVVA, collisions and nav meshes.
`session/lights.rs` is the example.
- The fields of these files are described already (`map_fields.rs` in sb-assets, sb-mapfiles and sb-nav).
- Read on the thread of the task. A panic on a thread of your own starts crash recovery.
- In Dark Souls II, lights, atlases and probes share one `gibhd`. A bank reads the binder again when it writes, and replaces only its own
  entry.
- What has to be saved with the MSB or not at all has a bank with `save_with_msb` of `FileKind::MSB`, as the generators of Dark Souls II have.
- The entries of a nav mesh and the edges of a limit area are `EntityData::Inside` their owner (`Navmeshes.Items[0]`, `Edges[0]`). Otherwise
  lookups by field name differ from C#, and the edges exist twice.

**Saving.**
- Ctrl+S and the automatic save write every open map, like C#. `map/save` writes only the named ones.
- A save doesn't check the map first: the page calls `map/check` before it (map-check-search).
- `SaveError.missing` says which object and fields have a name that nobody has. `fields` is empty when it is the name of the part's model.

**Names and references.**
- A reference is a name. `path {2}` means the second event of that name, and only Demon's Souls, Dark Souls, Bloodborne, Dark Souls III and
  Sekiro know it. With equal names the first is meant in the order of the saved file, which is kind by kind; in Dark Souls II it is the last.
- `follow_names` gives the changes that keep references right after a rename. It refuses a rename that would lose one.
- `references_to` and `references_from` are exact. `References` is for showing, and finds by name alone like the panel in C#.
- `transform_changes` of an object of Dark Souls II names columns of a param row. They go through the param's action, not `MapEdit::set`.

**Links.** `map/load`, `map/select`, `map/idselect` and `placebase` work. `sessionpreview` loads the map, and doesn't show
the variation yet. `propsearch` answers `Unsupported`.

**Placing maps in the world.** `placement_rules::place_in_world` says where, when a map is loaded. `MapSession::place` moves the root without an
undo step and without marking the map unsaved.

## Different from C# on purpose

- A map can't be loaded from two views at once, and one that is open isn't loaded again.
- Maps with equal model names load. C# stops at them.
- What C# loses in a save is kept: the byte order of Dark Souls maps, the format of Dark Souls II maps, the event version of Nightreign maps.
- Each light file gets only its own lights. In Dark Souls II, C# writes the lights of all matching files into each.
- If one map can't be saved, none of those to be closed is closed.
- References inside composite shapes and Sekiro's patrols follow a rename. C# leaves them behind.
- Lookups by entity ID work for every game, and names of characters also in Nightreign and Duskbloods.
- A rename that would leave a reference without its object is refused.

## Known and left

| What | Where |
|---|---|
| A load that was cancelled before its task began holds the queue until the next request | needs a change in `sb-contract` |
| Loads and open maps have no event of their own; `ViewChange::Active` is sent for them | `session/views.rs`, `sb-contract` |
| `enemy_by_id`, `asset_by_id`, `region_by_id`, `collision_by_id` and `next_unique` may go: nothing in C# calls their originals | `entities/find.rs` |
| Light probe groups show their name where C# shows `Entry n`; `ListRow.active` isn't set | `entities/names.rs`, `entities/commands.rs` |
| For 144 of 20,000 angles the map offset is 0 where C# has -0 | `session` |

## How it was checked

- Generators in `tauri/parity-app` (`MapRead`, `MapSession`, `MapEntities` and others) run the real C# classes. The fixtures are what they
  wrote, for made-up maps of ten formats.
- Random cases by the second agents: 25,100 saves of changed maps. The 13,941 that C# could write are the same byte for byte, apart from
  what C# loses. 250 runs of edits, undos, saves and loads, 8,000 commands from four threads, 370,000 placements of eleven games bit for
  bit, and 1,150 renames in each of nine games.

## Never verified

Real game files, the real Oodle library, Windows and macOS. Lights were compared with C# in five cases only. For the maintainer:

- A map of each game, opened and saved without a change, is the same as the original (already G6 in `PROGRESS.md`).
- With the first Map Editor window: change an object and a light in a map of each game, save, and open it in the C# program. Rests on it:
  everything that edits maps. Sekiro, Elden Ring, Armored Core VI and Nightreign need the real Oodle library.
- Dark Souls II: change one light and save. Only the file with that light changes. C# writes the lights of all matching files into each.
- Rename a part that others refer to, save, and load the map in the game. Rests on it: every rename.

## The random checks of map-session

They are on the branch `claude/handover-check-tools`, in `map-editor/checks`. `MapSessionFuzz.cs` is a generator for `tauri/parity-app` that lets the
C# save random edits, and `fuzz.rs` compares them; `random.rs` has random edits, undos, saves and loads, `racing.rs` commands from four
threads. The three belong under `crates/ed-map/tests/session.rs`, whose helpers they use.
