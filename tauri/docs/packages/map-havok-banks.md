# map-havok-banks: the collision and nav mesh files of a map

Crate `ed-map`, module `havok_banks`. The Havok files of the open maps, and the NVA files that place their nav meshes. It has no window. C#:
`HavokCollisionBank`, `HavokNavmeshBank`, the NVA part of `MapContainer`, and the undo actions `CollisionEditorAction` and `FallProtectionAction`.

## Where

- `store`: `HavokFiles`, the part of the project with the files of each open map. `visible_layers`: which collision is shown.
- `files`: `HavokFile` with what it has now and what is on the disk. `Layer`: high, low, fall protection.
- `archive`: the binders. BXF3 for Dark Souls Remastered, BXF4 for later games, BND4 for nav meshes. Lists read the headers only.
- `bank`: lists the files when a map loads, reads them on all processors, and saves them. Demon's Souls and Dark Souls have loose files.
- `steps`, `removal`: undoable steps that replace, add and remove files.
- `nav_data`: NVA and NVVA files as objects of the map, and `nav_mesh_files`, the mesh that each entry shows.

## Commands

| Command | What it does |
|---|---|
| `map/havok/files` | The collision or nav mesh files of a map, with their state |
| `map/collision/remove` | Task: removes collision files, as a step. The last of a binder stays, since new ones are made like it |

## For other packages

- Files are listed when a map loads, and collision only if `MapEditor_ModelLoad_Collisions` is on. Call `read_files` in a task to have their documents.
- A document never changes. Clone it, change the copy, and put it in its place with `replace_files`. That gives a step to run, alone or in a group. The file has
  to be read before, or there is nothing to undo to.
- `read_template` gives a collision of a layer from the disk to make a new one from. It refers to the types of its binder, as a new file in it has to.
- Each binder is a document of the map, so `Changes.docs` tells the views which binder changed. All its files count as changed then.
- Names are `l30_00_00_00_000100.hkx.dcx` for collision and `n30_00_00_00_000100` for nav meshes, whatever their case.

## Different on purpose

- Removing collision is a step, and the binder is written at the next save. C# writes it at once and can't undo it. The game's own loose files can't be
  removed, as a project can't hide a file of the game.
- A save writes only files that were changed. C# writes every file it has read in the newer games.
- A binder is written whole or not at all when one of its files can't be written. The other binders of the map are still saved.
- Files are kept for each map. In C# two maps with a collision of the same name share it.
- Sekiro's collision is read when it is asked for, as in the other games.
- A file that comes back by an undo gets its old ID if that is free.

## Changes on disk

Saving verifies the source of each edited member and reads the latest binder so that changes to other
members survive. Loose collision files and NVA or NVVA data have their own source checks. A new file
must still be absent when created. Check G155 on a disposable copy with a second writer.

## Compared with C#

Generator: `parity-app/Generators/MapHavokBanks.cs`: edits, new files, removals and saves in 11 games, with the names, IDs, compression and contents of all files
of the binders after each save. Dark Souls II: Scholar of the First Sin has no made-up file, and is only known to have the paths of Dark Souls II.
The undo, broken files and NVA files are tested without C#.

C# loses a pointer of the made-up tagfiles of `sb-havok` when it reads them, so the generator takes them as C# has written them once. The Rust reader keeps it.

## To check with real files

- Edit nothing but one collision, and save: only its binder is in the project, and the game loads the map.
- Remove a collision, save, undo, save: the binder has the same files as the game's.
- A map of Dark Souls III and one of Elden Ring show their nav mesh entries where the ground is.
