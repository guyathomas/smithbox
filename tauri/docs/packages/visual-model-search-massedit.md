# visual-model-search-massedit: finding models and objects, and changing many at once

`ed-model/src/search_massedit` and `ui/src/editors/model/search-massedit`: the tools Search and Mass Edit of the Model Editor. C#:
`Tools/Search/{ModelQuery,ModelQueryRunner,ModelSearchTool}.cs`, `Tools/MassEdit/*.cs`. Built like script-gparam-search-massedit.

## Where

- `query.rs`: the inputs of both tools, and how a text, a field and a value are compared.
- `fields.rs`: the fields of an object with their values as text, and what a step does to one.
- `found.rs`: what was found, with a copy of each object without its geometry for Mass Edit.
- `run.rs`: goes through the shown model, its file, or all files. Up to eight files are read at the same time.
- `plan.rs`: what the steps do to each object, and which fields can be set. `mass_edit.rs` does it.
- `search.rs`, `rows.rs`: the tool Search, and what the three lists have in common.

## For other packages

- `sb_core::matching::TextTest` is the text input of a search. The GPARAM Editor uses it too.
- `model_core::read_flvers` reads all models of a file one after the other and opens none.
- `ui_lists::go_to` shows a model, its root or an object, in the view that has the model already or else in the given one.

## How an edit is made

- A model that a view shows gets one step in the history of that view.
- One that no view shows is opened, changed for good and unsaved. It is closed once it is saved.
- One that a view keeps with its history is left alone, and the tool says so.
- An object that isn't as it was found, or is gone, is left out and counted.
- Deleting is only for models that a view shows. When something else needs one of the objects, nothing is deleted.

## Different on purpose

- The results are listed when the search is done or stopped, not one by one.
- Links between bones can also be changed in a model that isn't shown: they are kept right there too.
- A number that an enum can't hold is refused. C# cuts it to the size of the field, or takes one that has no name.
- Spaces around the text for an object are ignored.
- Dynamic is no field beside UseBoneWeights: it is the same value.

## Tests

`cargo test -p ed-model --test search_massedit --test search_massedit_parity`, `pnpm vitest run src/editors/model/search-massedit`, and
`e2e/visual-model-search-massedit.spec.ts`: a search in all models, a jump to a result, the same in Mass Edit, an edit of three models, undo and save.

`tests/fixtures/search_massedit.json` has 700 searches and 700 mass edits of a small model with what the C# finds and plans
(`parity-app/Generators/VisualModelSearchMassedit.cs`). No model of a real game was opened.

## To check with real files

- A search in all models of a game takes a bearable time, and Cancel stops it soon.
- After a mass edit of models that aren't loaded and Save All, the game shows them right.
