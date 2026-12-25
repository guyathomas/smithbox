# visual-model-ui-lists: the lists of the Model Editor

`ed-model/src/ui_lists` and `ui/src/editors/model/ui`: the files with models, the models in one, and the contents of the model that a view shows.
C#: `ModelSourceList.cs`, `ModelFileList.cs`, `ModelContentsView.cs`, `ModelCommandQueue.cs` and the actions Add, Duplicate, Delete, Order and Go To.
Finding, loading and changing models is in the rest of `ed-model` ([models](../handover/model-backend.md)).

## Where

- `choose.rs`: `model/view/choose` lists the models of a file and loads one. A click or a link only sets what a view is asked for (`asked` of
  `model/view/file`); `Files.svelte` starts the task for it, because files are read.
- `files.rs`: `model/files` with a list of files, and `model/file-models`. `edge:` and `grass:` ask `model/index-sidecars` first; the page asks
  `model/files/index` how far that is.
- `contents.rs`: the tree. Its rows are objects, but for the model and the kinds. A dummy under its bone is a second row of the same object, with the
  highest bit of the id set.
- What the lists keep is `ModelView::page`: the chosen file, what is folded and what is hidden.

## For other packages

- `ModelView::is_hidden` says what the viewport leaves out. A change is a `view-changed` with `Filter`.
- `RefIds` reads `200-299, 310`, for the dummy tool and the data transfer.
- `model/contents/reveal` opens what the last selected object is under and gives its row.
- Links: `model/load/<file>[/<Character, Asset, Part or MapPiece>/<map>/<model>]` and `model/select/<dummy, node, mesh or material>/<index>`. The
  second waits for a model that the first is loading.

## Different on purpose

- The eye with Shift is for all objects of a kind; in C# the key for that is Shift+S by default, held during the click.
- The row of the model starts open.
- A click on the row of the model selects nothing, and one on a kind opens or closes it.
- Bones and dummies whose parent doesn't exist are listed under Node, so that they can be repaired. C# leaves them out.
- A bone, a material or a mesh without a name is "Entry" with its place. C# leaves the row empty.
- Counts and labels of a kind follow each edit at once.
- A file that can't be read says why in the File List, with a button to try again.

## Left to others

- The viewport, Frame, Pull to Camera and Refresh Viewport: visual-model-scene.
- Highlight Changes from Vanilla, the save check and the history: visual-model-check-diff.
- The menu of dummies (Select All With Ref ID, Change Reference IDs): visual-model-transfer-export.
- Make Variant and Scale Character: the packages of these tools. Show in File Browser: core-file-browser.

## Tests

`cargo test -p ed-model --test ui_lists`, `pnpm vitest run src/editors/model`, and `e2e/visual-model-ui-lists.spec.ts`, which loads a model, moves a
bone by the mouse, undoes it, deletes a dummy, goes to another model and back, and saves.

Nothing was compared with the running C# program, and no model of a real game was opened.

## To check with real files

- A character, an asset, a part and a map piece load, and their contents are those of the C# program.
- `edge:` in Sekiro's Objects and Map Pieces finds the files with an EDGE file.
- Dark Souls II: the map pieces of a map are in one file, and the link of a map piece finds the model.
- A model with many bones scrolls and folds without a delay.
