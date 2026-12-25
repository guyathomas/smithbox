# visual-fx-ui-tree: the tree, the inspector and the curves of the FX Editor

`ed-fx/src/ui_tree` and `ui/src/editors/fx/tree`: what an effect is made of, and the values of its parts, for all eleven games. C#:
`Editors/FX Editor/GUI/{FxEffectTree*,FxInspector*,FxCurveEditor}.cs` and `Framework/FxCodecs.cs`. The steps that change an effect are
in `ed-fx/src/edits` ([visual-fx-edits](visual-fx-edits.md)); the shown effect and the selected part are in `FxViews`
([visual-fx-ui-list](visual-fx-ui-list.md)).

## Where

- `ui_tree/state.rs`: `TreeState`, what a view keeps of its tree: the opened rows, the variant, the previewed state, the value in the curve
  editor and the hidden nodes. The viewport reads the last two of `fx/tree/info` for what it plays.
- `ui_tree/tree.rs`: the list `fx/tree`, and `fx/tree/info` with what the menus need to know. The last cell of a row is its part as JSON. A
  row can be gone when it is asked for, as when another effect was opened: then it has no cells.
- `ui_tree/inspector.rs`: `fx/inspector`, the values of the selected part, each with what it is (a number, a color, a choice, a resource, a
  curve). `ui_tree/curve.rs`: the curve with the points of its graph, and its edits. `ui_tree/files.rs`: the textures, models and animations
  that a value can name, and importing one. `ui_tree/codec.rs`: `GameTextures`, the encoder for an imported picture.
- `tree/menus.ts` has the menus of all kinds of parts. A menu is made once, when it opens, so the clipboard and the templates are read
  before and kept in `Shared`.
- Numbers in the page are what the file has as `f32`, written short (0.1). One that wasn't changed goes back with the same bits.

## Different on purpose

- The curve editor is below the middle, not a tab behind the inspector, so that the value and its curve are seen together. The window
  can be moved.
- The graph has a button that shows the whole curve again.

## Left to others

- "Frame in Viewport", and playing the effect with the previewed state and without the hidden nodes: visual-fx-viewport.

## Tests

`cargo test -p ed-fx --test ui_tree`, `pnpm vitest run src/editors/fx`, and `e2e/visual-fx-ui-tree.spec.ts` with
`tests/fixtures/tree_project`: nodes are copied, hidden and replaced by what they start, a condition and a curve are changed, a key is
dragged, a model is picked, and the binder is saved. Its effects are made up, and the Game File Check rightly refuses them.

Nothing was compared with the running C# program, and no effect of a real game was opened.

## To check with real files

- The tree of a known effect has the same rows and warnings as in the C# program, for Elden Ring and for one older game.
- A color changed in the inspector and a key dragged in the curve editor look right in the game after a save.
- An imported texture shows in the game.
- "Inline Proxy" and "Extract to New Effect" leave an effect that looks as before in the game.
- A tree with some thousand nodes opens and scrolls well.
