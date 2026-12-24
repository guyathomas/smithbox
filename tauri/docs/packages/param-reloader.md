# param-reloader: params, items and SpEffects in the running game

Crate `ed-param`, module `reloader`, and the tools `param/reloader` and `param/give` in the page. It writes the params of the project into the running game,
and gives the selected items, or the selected SpEffect, to the player. C#: `Tools/Memory/` of the Param Editor.

The game is reached through the link of `sb-process` ([core-game-link](core-game-link.md)). For this package the link also attaches to a program that it has
no functions for (`Access::attach_to`), as Dark Souls has none.

## Where

- `offsets`: where the params are in the memory of a game, and the functions that give things. One file for each version of a game, in
  `Assets/PARAM/<game>/Param Reloader`, the same files as in the C# program.
- `write`: finds a param by its slot and writes the fields that differ, one at a time.
- `calls`: the memory for a list of items, and the machine code that calls the functions of the game.
- `give`: what can be chosen for an item, the effects of a relic, and the calls themselves.
- The page: `ui/src/editors/param/reloader/`. The shortcuts and the menu Tools > Game Memory > Reloader do the same as the page.

## Commands

| Command | What it does |
|---|---|
| `param/reloader/panel` | Whether the game has a reloader, and why nothing can be sent to a game here |
| `param/reloader/reload` | A task: writes the param that a view shows, or all of them. Tells what wasn't written, and why |
| `param/give/panel` | What can be chosen for the row that a view shows |
| `param/give/values`, `param/give/gems` | What a slot of a relic can have, and the Ashes of War |
| `param/give/items`, `param/give/sp-effect` | Tasks: give it to the player |

A tool isn't shown for a game that has no offsets for it.

## Different on purpose

- With "Automatically Use Latest" the offsets of the running version are used if there are any. C# always takes the newest.
- After a reload, all that wasn't written is told in one place, and how many values were different.
- Bits that no field has stay as the param has them. C# writes 0 there.
- The next call into the game waits for the one before, also when that takes longer than 30 seconds. Its memory stays until it has ended.
- On Linux and macOS the tools say that no game can be reached.

## Compared with C#

Generator: `parity-app/Generators/ParamReloader.cs`, on all 16 files of offsets. Equal are: every pattern, distance and slot; the memory for the items in each
of the five layouts; and the code that is run in the game, byte for byte, with and without the steps for a relic.

Without C#: writing the params, against a made-up game with the memory of Elden Ring, Dark Souls and Dark Souls II, and giving things in Elden Ring and
Nightreign. No real game was reached.

## To check with a real game, on Windows and without anti-cheat

- Change a value of a row, Reload Selected Param: the game shows it. Then all params, with each game you have.
- Give a weapon with an upgrade and an Ash of War, several items at once, and in Nightreign a relic with chosen effects.
- Give a SpEffect.
- At the title screen giving says that a character has to be loaded, and the game goes on.
