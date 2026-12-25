# param-row-name-generator: names for rows from what they are linked to

Crate `ed-tools`, module `row_names`, and the tab "Generate" of the Row Names tool. Rows without a name get one from their text, from time acts and behavior
files, from the rows that lead to them, and from the texts, rows and aliases that their fields lead to. C#: `Tools/Row Name Generator/` of the Param Editor.

## Where

- `mod`: the commands, the preview, and the step that gives the names.
- `generator`: `Generator`, which goes over the rows in rounds. A name of one round can name other rows in the next.
- `rules`: the params that have a rule of their own, such as `NpcParam` (its character) or `ItemLotParam` (its items).
- `links`: which fields lead to rows, texts or aliases, from the metadata. `text`: what makes a name of a text.
- `animations`: `Characters`, what the time acts and behavior files say of a character. They stay with the project until it is asked to read them again.
- The page: `NamesGenerate.svelte` in `ui/src/editors/param/data_transfer/`, with the entries in its menus.

## Commands

| Command | What it does |
|---|---|
| `param/names/generate` | A task: finds names for the selected rows, a param or all. With `apply` it gives them at once, otherwise they become the preview |
| `param/names/generated` | How many names the preview has. The list of the same name has its rows |
| `param/names/apply-generated`, `param/names/clear-generated` | Gives the names of the preview in one step, or forgets them |
| `param/names/reread-animations` | Time acts and behavior files are read again the next time |

## What to know

- The first time that rows of `BehaviorParam` are named, the binders of their characters are read, outside of the lock. That takes a while for all params.
- They are read from the files, so changes in the Time Act Editor count once they are saved, as in C#.
- The preview knows its rows by their IDs in the program, so it can be applied after other edits. Loading the params again makes it useless, and it says so.

## Different on purpose

- There is one preview for a project, not one for each view.
- Without "Referencing Rows" no name comes from there. C# still takes them from there as long as the rules are on, for params without a rule.
- A text of a DLC is taken when that of the base game can't be a name. In C# that depends on a setting for how the list shows texts.
- A param that has no FMG for a DLC gets no texts from FMGs whose name isn't known. C# takes those of all of them.
- When a language has several files with the same FMG, the order of the files decides. In C# the order isn't fixed.
- Of HTML entities only the common ones and those with a number are known.

## Compared with C#

Generator: `parity-app/Generators/ParamRowNameGenerator.cs`, on made-up params of Elden Ring, Nightreign, Sekiro and Bloodborne: about 40 params each with
random links to rows, texts and aliases, time acts of seven characters, and a behavior file in two of the games. Equal are the names of all rows with nine
sets of options, about 9,800 in all, with their sources and what is said of them. C# gets the attacks of the time acts as a list there, so how it reads the
files wasn't compared; the states are read by both.

## Tests

`cargo test -p ed-tools`, `pnpm vitest run src/editors/param/data_transfer` and `e2e/param-row-name-generator.spec.ts`. No file of a real game was used.

## To verify by hand

G83 in [the list](../PROGRESS/to-verify.md).
