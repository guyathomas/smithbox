# havok-break-data: into which pieces the objects of a map break

Crate `ed-map`, module `break_data`. Demon's Souls, the Dark Souls games, Bloodborne, Elden Ring and Nightreign keep for each map which of its objects break,
and into which pieces. A new object doesn't break until these files list it. This makes them anew from the saved map. It has no window. C#:
`BreakDataBuilder`, `BreakDataGenerator`, and `GenerateBreakData` of `MapActionHandler`.

## Where

- `builder`: the files of one map, from its objects, those of the game's map and the game's files. No project, no disk.
- `templates`: for each model that breaks, the data of one instance in the game. A new object gets a copy of it.
- `generator`: reads and writes the files of a project. The templates are read once for each project (`BreakTemplates`).

| Games | File | What it lists |
|---|---|---|
| Demon's Souls, Dark Souls, Bloodborne, Dark Souls III | BREAKOBJ | A place for each object, in the order of the map |
| Dark Souls II | BREAKOBJ2 | Objects by `ObjectInstanceID` |
| Elden Ring, Nightreign | BREAKGEOM, up to three for a map | Assets by model and `InstanceID` |

## Commands

| Command | What it does |
|---|---|
| `map/break-data/available` | Whether the game has break data |
| `map/break-data/generate` | Task: makes the files of the named maps, or of all, and writes those that differ. The answer says which |

The page names the open maps for "Generate for Loaded Maps", and none for all. It has to ask for a save first, since only what is saved is looked at.
A map with unsaved changes gives a warning. The descriptions of the window are in `DestructionGenerationTool`, among them that new objects need an ID of
their own.

## Different on purpose

- Files that aren't compressed can be read. C# fails for them, also when it has written them itself, so it could be used only once for Dark Souls: Prepare
  to Die Edition and Dark Souls II.
- A file that is replaced leaves a backup if the user has turned them on, as after a save.
- The task can be cancelled between two files. What is written by then stays, and each file is whole.

## Compared with C#

Generator: `parity-app/Generators/BreakData.cs`: nine maps in each of the nine games, with objects that are unchanged, renamed, of another model, new and
removed, files that don't fit their map, that are out of date, and one that can't be read. The written files are the same byte for byte before they
are compressed, and so are the log lines. Templates of which most are in another file (`asset_lod`) are tested without C#.

## To check with real files

- Generate for all maps of an unedited project: nothing is written.
- Copy a breakable object in the Map Editor, save, generate: the copy breaks in the game.
- Dark Souls II, whose files nobody has looked at yet for whether they are compressed: the game still loads the map.
