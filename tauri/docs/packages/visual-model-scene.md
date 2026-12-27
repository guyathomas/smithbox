# visual-model-scene: the 3D view of the Model Editor

`ed-model/src/scene` and `ui/src/editors/model/scene`. C#: `Framework/{ModelScene,ModelViewportFilters,ModelViewportLabels}.cs`,
the viewport half of `GUI/ModelEditorView.cs`, and `Tools/Actions/{FrameAction,PullAction}.cs`.

## Where

- `mod.rs`: `ModelScenes`, a part of the project, with the viewport of each view. An event only tells the viewport that something
  changed: the project is read when its next picture is due.
- `owner.rs`: `Owner` is the `ViewportOwner`. It reads the shown model, writes it in memory, loads that and swaps it in for one picture.
- `picture.rs`: what the project says is to be seen now. `shown.rs`: the proxies made from it, their places and bounds.
- `resources.rs`: the loaders that all model viewports share, and the lists of texture files for a model.
- `commands.rs`: `model/viewport/*`.

## For other packages

- `ModelScenes` finds the open viewport of a view. `resources::load_textures` has the texture files of any model.
- `Shared.viewports` on the page has the id of the viewport of each view, and `inViewport` what can be done with it.
- `placeOf` in `scene/labels.ts` puts a point of the world over a picture.
- `below` puts a panel under another one, `toolsIn` puts the Tools panel elsewhere, and `typing={false}` leaves the letters in a list to
  the shortcuts. An editor with a viewport needs all three.
- Still to come: EDGE points and grass (visual-model-edge-grass), animations, parts of a character and masks
  (visual-model-preview-tools), pictures of all models (visual-model-snapshots).

Never lock the project while `Open::shown` is locked.

## Different on purpose

- The model is always drawn from its document, so what is drawn is what would be saved. The old one stays until the new one is there.
- While meshes are dragged only their proxies move. The edit, one undo step, is made at the end.
- Letters in the contents are shortcuts, as in C#: F frames, X pulls. They no longer go to the row that begins so.
- Tools are under the properties instead of behind them.
- Labels are text of the page over the picture, not drawn into it.
- Without a graphics card the panel says so and can be tried again. The other panels work.
- With live preview off, Pull still redraws its meshes.

## Tests

`cargo test -p ed-model --lib scene` draws with a real device, `pnpm vitest run src/editors/model`, and
`e2e/visual-model-scene.spec.ts`: the bones of a model with their names, framed with F. No model of a real game was opened.

## To check with real files

- A character of each game looks as in the C# program: its textures, its bones and its dummies.
- Dragging meshes, bones and dummies of a big character is smooth, and undo puts them back.
- Editing a property redraws the model quickly enough with live preview on.
