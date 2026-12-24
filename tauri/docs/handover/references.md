# Handover: references between data

Written on 2026-12-23 for an agent that knows nothing of the sessions before. The text can go into `tauri/docs` as it is.

## State

Both packages are on `main`, each checked against the C# code by a second agent. Nothing is on a branch or only on a machine.

| Package | Where | Pull request |
|---|---|---|
| core-reference-helpers | `crates/sb-core/src/reference_helpers`, `ui/src/lib/references`, `ui/src/lib/props` | 32 |
| param-references | `crates/ed-param/src/references`, `ui/src/editors/param/references` | 53 |

What it does: a value in a property grid that stands for something else (a param row, a text, an effect, a sound, a talk
script, an alias, an option of a project enum) shows its name, goes there with a click, and has a list to pick another one
from. The Param Editor also has texts in the row list, graphs of rows, colours, "how often is each value there" and "what
refers to this row".

## How it fits together

- An editor says what a field means with a `Decorator` that gives each row a `Link` (`reference_helpers::add`).
- The editor that owns the target registers a `Resolver` for its links: `r.service::<dyn Resolver>(..)`. The one method to
  write is `resolve(&Project, &Link, i64) -> Option<Resolved>`; `None` means a link of another editor.
- `resolve` runs under the project's lock for every field on screen, so it must not read files. It answers
  `Resolved::Reading`, and the editor sends `doc-changed` once the data is there; then every grid with links asks again.
- "Search for References" asks every registered `UsedBy` service. An editor that refers to params adds one.
- `Decoration::Action` in a field's menu runs an edit or a task. `Decoration::IsReference` gives a value the colour of a
  reference also when it finds nothing.

## What is left, in the order of use

1. **Row name tool: Inherit and Proliferate.** The page (`ui/src/editors/param/data_transfer`, pull request 61) only offers
   names from aliases. The edit command for the rest is there: `param/references/take-names` with
   `{ view, field, from, append }`. `from` is `'Rows'` (names of referenced rows), `'Texts'` (texts that the field refers to),
   `'RowTexts'` (the text of the row itself, `field` is `''`), `'Aliases'`, or `null` for the other way round, where the
   referenced rows get the names. `append` is what stands between the old and the new name; `null` replaces the old one.
2. **Resolvers of the other editors.** Params have one, and sounds with pull request 38 (ed-sound). Effects and talk
   scripts show at most their alias until ed-fx and ed-esd register theirs. Only params have a `UsedBy`.
3. **Play button beside a sound.** The menu of a value gets "Play" from `Found::play` with the resolver of pull request 38. The
   small Play/Stop button beside the value, which the C# app has, isn't drawn yet. Its task is `sound/play-number` with
   `{ number, soundType? }`, also in 38, and `sound/stop` ends the sound. A stop that is sent in the same moment as the
   task comes too early, so the button should cancel the task as well.
4. ~~Warning beside event flags~~: done with [core-event-flags](../packages/core-event-flags.md).
5. **Icons of items beside a value**: needs renderer-icons. The metadata is read already (`FieldMeta::icon_config`).
6. **What values lead to in the columns for the game's and the compared values** isn't shown, only in the first column.

## Differences from the C# app on purpose

They are listed in pull request 53. The one that shows most: the curve of an FCS in Armored Core VI is drawn from five
distances and five rates. The metadata names only some of them, so the C# app draws a wrong curve.

## Not verified

No real game file was tried. What the maintainer should look at, on Windows:

- Names under fields, Ctrl+click, Ctrl+Shift+click, and the menu of a value, in Elden Ring, Dark Souls II (groups of params)
  and Armored Core VI (field at an offset). All links between params rest on it.
- Texts after row names, "Go to Text", and a search for a weapon by its text.
- Graphs of `CalcCorrectGraph` (Elden Ring) and `EquipParamFcs` (Armored Core VI), and the export to a file.
- A colour in `PhantomParam`, taken back with one undo.
- "Show in the file manager" on a value that names a file, in an unpacked game.
- "Search for References" on a row that is used a lot, such as an effect: how long it takes.

## Traps

- Tests are in `crates/ed-param/tests/references.rs`. Its `World` makes a small project with params, texts and aliases.
- An alias file in a made-up project adds to the app's list and doesn't replace it, so an ID that should have no name can
  have one.
- `.smithbox/Assets/PARAM/<game>/Param Meta/<name>.xml` of a project counts only with the setting
  `Param_Editor_Enable_Param_Meta_Override`, which is off by default and read when the params load.
- Loose texts of Dark Souls II are found only where the game has them: `menu/text/english/talk/m10_04_00_00.fmg` loads, the
  same file one folder up doesn't.
- An edit command must call `project.take_back()?` before it builds its action. Otherwise a value that is being dragged
  becomes the old value of the undo step.
- The curves in `tests/fixtures/references/curves.json` come from the C# code: `parity-app/Generators/ParamReferences.cs`.
