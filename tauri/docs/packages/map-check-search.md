# map-check-search: the check before a save, the game's maps to compare with, and search

Crate `ed-map`, module `check_search`. It has no window. C#: `MapCheck`, `MapVanillaCompare` with `MsbDiff`, and `MapContentTreeSearch`.

## Where

- `check`: `check_maps`, the problems of open maps; `stops_save`. `connects` has the connect collisions of Elden Ring.
- `vanilla`: `VanillaMaps`, the part of the project with the game's maps, and how objects differ from them.
- `search`: `MapSearch`, a search that is parsed once.

## Commands

| Command | What it does |
|---|---|
| `map/check` | The problems of all open maps, or of those with the given names, and whether they stop a save |
| `map/search` | The objects that match, why terms can't match anything, and whether the game's map has to be read first |
| `map/vanilla/read` | Task: reads the game's map once. False when the game has none |
| `map/vanilla/compare` | The status of an object, and the fields that differ with both values |
| `map/vanilla/removed` | What the game's map has and this one hasn't |
| `map/vanilla/revert`, `map/vanilla/restore` | Steps: fields as in the game; objects of the game back into the map |

Rows of the list `map/entities` have the status as `vanilla`. Its argument `search`, `{ text, exact }`, leaves only what matches.

## For the pages

- Call `map/check` before a save that the user asks for, if `MapEditor_SaveCheck_Enabled` is on, and offer to save anyway. C# doesn't check on an autosave
  or on exit. `MapEditor_SaveCheck_Stop_On_Warnings` is in `stopsSave` already.
- Call `map/vanilla/read` when a map is loaded. Until then all statuses are `None`, and `modified` and `added` find nothing.
- A broken reference has the `path` of its field, to clear it with `map/field/clear-references`.

## Left out

The warning about a connect whose collision isn't in the files of its map. It needs the collision files, which come with map-havok-banks.

## Different on purpose

- References inside shapes are checked too, and those to an event of a type that a save doesn't look in, as `PatrolInfoName` in Bloodborne. Both make a save fail.
- Names that differ by case, and `path {2}`, count as found, as a save finds them.
- An object with the name of one of another type in the game is compared by all fields that both have by name. C# only compares those of the common base class,
  and can call it unchanged.
- A search for `= 0.1` finds the 32-bit number that is shown as 0.1, columns of the rows of Dark Souls II can be searched, and `=` takes a position as `1,2,3`.
- Colors are shown as `red, green, blue, alpha`.
- The game's map stays as it was read. Restored objects are copies, so nothing is read again after a step.

## Compared with C#

Generator: `parity-app/Generators/MapCheckSearch.cs`: 13 maps of all games with random edits. Problems, statuses, differing fields, removed objects, and searches
with every comparator. Rows of Dark Souls II are tested without C# in `tests/entities.rs`, as it needs more of a project for them.

## To check with real files

- An unchanged map of each game has no errors, and all its objects are `Unchanged`.
- Change an enemy, revert it, and save: the file is as before.
- Delete an object that others refer to: the check names each of them, and restoring it clears them.
