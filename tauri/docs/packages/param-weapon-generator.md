# param-weapon-generator: the infusions of weapons

Crate `ed-param`, module `weapon_generator`, and the tool `param/weapon-generator` in the page. From the selected weapons it makes the infused ones, as rows with
texts, by rules for what an infusion changes. The rules can be learned from weapons that are infused already. C#: `Tools/Weapon Generator/` of the Param Editor.

## Where

- `store`: the settings, in `.smithbox/Workflow/Weapon Generator/Weapon Generator.json` of the project, as C# writes them. `workflow_file` of the crate reads
  and writes such files; the Modified Filter has its own with it.
- `rules`: what a rule makes of a row. `learn`: rules from the rows that are there. `generate`: `Plan`, the rows that would be made, and the step that makes them.
- `texts`: the titles of weapons, and the texts for new ones.
- The page: `ui/src/editors/param/weapon_generator/`. What was learned and made last stays with the project while other tools are shown.

## Commands

| Command | What it does |
|---|---|
| `param/weapon-generator/load` | A task: reads the settings when they weren't yet, or when another program changed them |
| `param/weapon-generator/panel` | The settings, and what would be made of the rows that are selected in a view |
| `param/weapon-generator/params`, `param/weapon-generator/fields` | What there is to choose from |
| `param/weapon-generator/change`, `param/weapon-generator/learn` | Tasks: one change of the settings, or infusions from the project. Both write the file |
| `param/weapon-generator/generate` | The rows and texts, in one step |

No event tells of the settings. The page asks again after each change that it makes.

## Different on purpose

- The texts are added in the same step as the rows. In C# they are a step of their own in the Text Editor.
- All rows that were made are selected, and after an undo the weapons again.
- A value that a bitfield has no room for leaves the field as it is, like every rule that fails. C# writes a part of it.
- A rule that is changed no longer says how many rows it fits.
- Why a rule failed is told beside the result, not only in the log.
- Clearing the infusions asks first.
- Settings that can't be read are kept in a `.bak` file, and what only a newer version knows stays in the file.

## Compared with C#

Generator: `parity-app/Generators/ParamWeaponGenerator.cs`, on made-up weapons of the Dark Souls remaster, Elden Ring, Dark Souls III, Demon's Souls and
Bloodborne. Equal are: the infusions that are learned, with and without titles and with the rules for damage, as the text of the settings file; the rows that
are planned, their names, each value that a rule changes, and why the others fail; and settings files that are read and written.

Without C#: the texts, the undo, and the changes of the settings, with a small project of Elden Ring.

## To check with real files

- Learn from Project on an unchanged Elden Ring, Dark Souls III and Dark Souls: the same infusions and rules as in the C# program.
- A new weapon with its infusions: they are in the game with their names, and one undo takes rows and names back.
- Settings that the C# program saved appear, and it reads what is saved here.
