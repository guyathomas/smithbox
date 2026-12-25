# visual-model-transfer-export: Data Transfer, OBJ files, Used By and the dummy tool

`ed-model/src/transfer_export` and `ui/src/editors/model/transfer-export`: three tools of the Model Editor, and two items in the
menu of a dummy. C#: `Framework/ModelDataTransfer.cs`, `Tools/Data Transfer/`, `Tools/Model Export/` without the collision
materials, `Tools/{ModelInstanceFinder,ModelDummyTool}.cs`.

## Where

- `copy.rs`: what is taken out of a model, and the one undo step that puts it into another. Bones are found by name.
- `sources.rs`: the model that a view copies from, with its unsaved edits, and the list `model/pick-file`.
- `transfer.rs`: the commands of the tool, and JSON files and the clipboard.
- `obj.rs` makes the texts of the OBJ and MTL files, `export.rs` writes them with the axes and the folder of the settings.
- `used_by.rs`: an index of all parts of the maps by their model, for the project and for the game. The views share it.
- `dummies.rs`: selecting dummies by their reference IDs, and changing these.

## For other packages

- `ui_lists::select_objects` selects objects of the shown model.
- Used By goes to `map/load/<map>` and `map/select/<map>/<part>/Part`. The second one loads the map too.
- `FilePicker.svelte` finds files with models by a part of their name.

## Different on purpose

- What is going to be left out, and why, is shown before the copy.
- A file with a color outside of 0 to 255 or a tiling type that doesn't exist is refused. C# puts such numbers into the model.
- The OBJ file is named after the model. It is made from the shown model as it is at that moment.
- The output folder must be a whole path.
- The dialog for a JSON file begins where the last one was, not in the output folder of the project.
- Models to export are found by their name, without tabs for their kinds.
- Up to eight maps are read at the same time.

## Tests

`cargo test -p ed-model --test transfer_export --test transfer_export_parity`, `pnpm vitest run src/editors/model`, and
`e2e/visual-model-transfer-export.spec.ts`: copy from a model, out to a file and in again, an OBJ file, the dummies with an ID, and the
parts of a map.

`tests/fixtures/transfer_export.json` has 60 files, 200 copies and 80 OBJ files of random small models as the C# makes them
(`parity-app/Generators/VisualModelTransferExport.cs`). No model or map of a real game was opened.

## To check with real files

- Dummies and a material copied from one character to another work in the game.
- An OBJ file of a character opens in Blender, the right way up and with its UVs.
- Used By reads all maps of Elden Ring in a bearable time, and finds a map piece with Use Loaded Model.
