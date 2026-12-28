# visual-material-ui: the Material Editor

`ed-material/src/lists.rs` and `ui/src/editors/material`: the binders and their materials, the parameters, the textures with small
pictures, and four tools. C#: `Editors/Material Editor/{GUI,Framework,Tools}`. What reads, changes, checks and saves materials is in the
rest of `ed-material` ([visual-material-core](../formats/visual-material-core.md)).

## Where

- `lists.rs`: `material/containers` and `material/files`, with the view as their argument, and `material/texture-names` with a text.
  What a list shows and searches is kept in the view (`edit/views.rs`): `material/view/search-list` and `material/view/show-kinds`.
- `ui/shared.svelte.ts`: `useMaterials`, which every panel and tool calls. What a project keeps while no panel shows it (both scans, the
  last search of a view, the last check) is in `Shared`.
- `ui/Properties.svelte`: both grids, which are one component with a `section`. `ui/About.svelte` is what stands above them, `ui/rows.ts` has
  the menus of their rows, and `ui/parts` draws the `Custom` decorations. `material-texture` has an empty name where there is no path.
- `ui/transfer.ts`: materials and entries as JSON, by the clipboard and by files.
- `tools`: Search with its mass edit, Used By, Shader Information, Problems.

## Live Preview

View → Live Preview controls when the map and model viewports pick up material edits. The panels wait for 350 ms
without an edit and for the current drag to end. With the switch on, MCP map and model captures apply pending
changes before drawing. With it off, the viewports wait for a successful save of the affected binder.

`MaterialPreview` in `sb-resources` groups changes by project and binder, including both names of a rename and changes
from undo and redo. `sb-render::editor::Assets` reloads matching model resources once for the shared pools. Each
mounted Model Editor also checks the last refresh of its FLVER's materials. A refresh leaves unsaved models alone.

## Different on purpose

- A name applies with the button of its dialog. The values of the search apply with "Search" and "Apply", or Enter.
- A material that can't be read is listed in grey and can't be selected.
- What the last search found is searched again after an edit, as in C#, and stays when the tool is closed.
- Delete, Duplicate, Copy and Paste have their shortcuts in the file list. The C# program has none there.
- A texture is also picked with a button at its path, not only with a right click.

## Left to others

- Pictures of textures that a viewport has loaded belong to the viewport packages.
- The tool Merge is visual-material-merge, In-Game is visual-material-reloader.
- A click on a model in Used By goes to a page that comes with visual-model-ui.

## Tests

`cargo test -p ed-material --test ui`, `pnpm vitest run src/editors/material`, and `e2e/visual-material-ui.spec.ts`, which goes from opening a
project over a copy, another shader, a texture, a search, both scans and a check to the saved binder, with `tests/fixtures/ui_project`. That
has a file broken on purpose, which the Game File Check rightly refuses, so the test saves with "Save Anyway".

The `ed-material` saving tests cover publishing edits on capture and save, including failed and concurrent writes.
The `ed-model` scene test `mounted_capture_refreshes_matching_materials_without_replacing_unsaved_models`
checks a live viewport with a synthetic FLVER. The model viewport browser tests check timing and cleanup.

Nothing was compared with the running C# program, and no material of a real game was opened.

## To check with real files

- The lists of an installed game are as in the C# program, also with each kind and with "Modified Only".
- The pictures are the right textures in the right colours, and come while scrolling through a material with many of them.
- A copy of a material with another texture, saved, shows on a model that names it in the game.
- Exported materials can be read by the C# program, and the other way round.
