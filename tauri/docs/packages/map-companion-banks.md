# map-companion-banks: the other files of a map

Crate `ed-map`, module `companion_banks`. The files beside an MSB that hold something of the map: invade points, walls, fog, light, nav meshes of the older
games. It has no window and no commands. C#: `AutoInvadeBank`, `MultiPlayerWallBank`, `FogVolumeBank`, `MapLimitBank`, `LightAtlasBank`, `LightProbeBank`,
`AssetConfigurationBank`, `MfrBank`, `WallBank`, `EdgeBank`, `NvmBank`, `NgpBank`, `NavigationBank`, `PrefabAssetBank`, and the actions `Navigation*`,
`MfrEditAction`, `EdgeEditAction` and `WallPaintAction`. What draws walls, edges and fog volumes belongs to map-scene.

## Files whose entries are objects of the map

`lists` says for each kind which games have it, how its files are called and what its objects are. `list_bank` reads and saves them all.

| Kind | Games | Objects |
|---|---|---|
| AIP | Elden Ring | invade points, in one binder for all maps |
| MPW | Elden Ring | walls that only guests can't pass |
| FVB | Elden Ring, Nightreign, Armored Core VI | fog volumes |
| MSLD | Armored Core VI | the limits of an area with their edges |
| BTAB, BTPB | Dark Souls II, III, Bloodborne | baked light of parts, and light probes |
| ACB | Dark Souls II | settings of assets |

They are edited with the actions of [map-actions](../handover/map-editor.md), like the objects of an MSB.

## Files that are held whole

`CompanionFiles` is the part of the project with them: `regions` (MFR, Elden Ring), `walls` and `edges` (Sekiro), `nvm` (Demon's Souls, Dark Souls), `ngp`
(Dark Souls II), `nvcs` (what connects the nav meshes of two maps). A file there never changes. Clone the content, change it, and give it to
`replace_companions`, which returns the step to run, alone or in a group.

- `navigation_map(cx, map, known)` joins the NVA, the nav meshes and the NVC files of an open map. It decodes nav meshes, so call it in a task and pass the
  last result as `known`. `replace_navigation` puts an edited one back as one step. The entries of its NVA stay objects of the map.
- `nvm_map` and `ngp_map` do the first for the older games. Put those back with `replace_companions`.
- `vanilla_navigation_map`, `vanilla_nvm_map`, `vanilla_ngp_map`: the same of the game's files.
- `WallMarks::remapped` keeps the marks of a collision when its triangles get other numbers.
- `prefab_members`: the parts that an asset of The Duskbloods is made of. It reads a map each time, so keep the result.

## Different on purpose

- A file is only written when something in it changed. C# compares what it would write with what is there, so it also writes a file that it only writes
  differently. MPW and MSLD keep their version. C# writes the version it knows.
- An MFR or NVC file that has nothing any more is removed from the project. C# leaves it.
- Two open maps with one NVC file show the same edits. Unloading a map without saving takes its edits back in the other one too.
- A binder that all maps share is read again at a save, and only the files of the maps that are saved are replaced.

## Compared with C#

Generator: `parity-app/Generators/MapCompanionBanks.cs`: 16 cases in 9 games, with edits, copies and removals, the objects of the map, and the names, IDs,
compression and contents of all files after each save. Undo, files of two maps, `replace_navigation`, the game's own files and prefabs are tested without C#.

New files are compressed with Oodle, which the tests don't have, so a new file is only tested in binders and beside another NVC file.

Of 19 deliberate mistakes 11 passed the tests at first. Four of those have a test now: the marks of a collision whose triangles get other keys, and edits that
are given up. Not tested: a map whose own unsaved edits stay when another map with the same file is unloaded, the place of new nav mesh entries among all
objects, and the place of nav mesh rooms in a map that is moved as a whole. The other four only write a file again that is the same.

## To check with real files

- Elden Ring: move an invade point, save, and look at `other/autoinvadepoint.aipbnd.dcx` in the project: it still has the points of the other maps.
- Sekiro, Dark Souls III and Dark Souls II: load a map, save it without edits: none of these files gets into the project.
- Dark Souls: a map with nav meshes loads without an error in the log.
