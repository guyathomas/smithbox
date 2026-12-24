# visual-fx-edits: the edits of effects, and what uses them

Crate `ed-fx`, module `edits`. Every edit of an effect is one step of undo. Also here: which effects, params, time acts and maps use an effect, the check of
the project's effects, and what the user keeps with the project (notes, templates, favorites). It has no window. C#: `Actions/` and `Framework/` of the
FX Editor.

## Where

- `step`: `FxStep`, a step of undo made of `FxChange`s that take each other back. An edit of a value keeps the item as it was; one of the tree keeps the
  effect as it was, whose clones share what didn't change. Items keep their ids through undo and redo, so what is selected stays.
- `values`: values, curves, modifiers and exits. `tree`: everything about nodes, configs, slots, states, exits and actions, for all formats.
- `nodes`: labels, problems and slots of nodes, state maps, and what becomes of a Proxy node. `clipboard`: what was copied.
- `lookups`: who starts an effect, its textures and models, examples of actions. `references`: time acts and maps. `project_check`: the check.
- `notes`, `templates`, `favorites`: files in `.smithbox/Project/FX/`, which the C# app reads too. What is removed goes to an `.archive` beside it, as there.

## Commands

| Command | What it does |
|---|---|
| `fx/value/set`, `fx/value/modifier`, `fx/exit/set` | Edits of values. With `isLive` it is only shown while it is dragged; the last one has to come without it |
| `fx/tree/edit` | An edit of the tree. The answer says what to select |
| `fx/tree/copy`, `fx/tree/clipboard` | Copies a node, action or call; what can be pasted |
| `fx/tree/nodes`, `slots`, `proxy`, `exits-into`, `action-choices` | What the tree shows, and what a dialog asks before an edit |
| `fx/lookups/scan` | Task: reads all effects. Needed for slots, new actions and exits of the older games, and "Used By". Until then only open effects are known |
| `fx/lookups/used-by`, `using-resource` | What an effect uses and is used by; effects with a texture or model |
| `fx/references/scan`, `info`, `uses` | Task that reads every time act and map, takes minutes; what it found, also in an earlier session |
| `fx/check/run`, `result`, `fx/compare` | The project check; two effects, or one and the game's own |
| `fx/notes/...`, `fx/templates/...`, `fx/favorites/...` | What the user keeps |

What the dialogs of the effect list do (a copy of an effect, another ID, deleting, importing, reverting, which binders it is in, its alias) comes with
`visual-fx-ui-list`. `FxChange` has what they need.

## Different on purpose

- A copied node and a copied action are kept beside each other, for all views of the project. In C# each view has its own, and only the last thing copied.
- An edit that isn't possible is refused with a reason, and leaves the effect as it was.
- Undo puts back the item itself, with how the file stored it. C# puts back a copy, so the file differs after it.
- A modifier or a curve with the wrong number of components is refused. C#'s windows can't make one.
- The scan of time acts and maps reads files as they are saved, and not maps that are open.
- A texture that the preview didn't find isn't among the problems of a node yet. That comes with the viewport.

## Compared with C#

Generator: `parity-app/Generators/VisualFxEdits.cs`: for Dark Souls III, Sekiro, Elden Ring, Armored Core VI and Nightreign an effect with every kind of node, and
nodes that are wrong in every way that C# looks for. The same are: labels, problems, slots, and why a Proxy node can't be taken in or what it would change; the
effects that are started and the textures; and, byte for byte, the effect after each edit of each state, node and config, with undo and redo between them.

Without C#: values, curves and exits (what sets them is compared in `sb-fxmodel`), the older games (their operations are compared there too), the files of the
user, and the searches in params, time acts and maps, with files made for it.

## To check with real files

- "Used By" and the scan of a whole game: how long it takes, and that nothing is in the log.
- Extract a node, save, and play the effect: it looks as before.
- The files in `.smithbox/Project/FX/` of a project that the C# app was used with: notes, templates and favorites are there, and C# still reads them after an edit.
