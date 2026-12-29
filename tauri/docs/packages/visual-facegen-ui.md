# visual-facegen-ui: the pages of the FaceGen Editor

`ed-facegen/src/ui` and `ui/src/editors/facegen/ui`: the list of faces, their fields, who wears them, and the tools Randomise, Face
Library and Problems. C#: `Editors/FaceGen Editor/{FaceGenEditorView,Views,Tools}`. What is done with a face, the layout and the files
are in [visual-facegen-core](visual-facegen-core.md).

## Where

- `facegen_core/view.rs`: `FaceView`, what the editor shows: the param, the shown face, the selected ones, the search for fields and the
  copied group. Each change sends `view-changed` of the editor `facegen`.
- `ui/panel.rs`: `facegen/panel`, what every page asks for first, and `facegen/references`. `ui/faces.rs`: the list `facegen/faces` and
  what is done with its rows. `ui/characters.rs`: the list to assign a face from. `ui/fields.rs`: the property source `facegen/face`.
  `ui/groups.rs`: copying a group of fields to other faces.
- The faces are rows of the Param Editor. Copying, renaming, reverting and the ID go by its commands, with its clipboard, and the pages
  use its dialogs (`ui/src/editors/param/ui_shell_lists`).
- Every edit is a step of the Param Editor. `defineHistory` in the shell says so: undo, redo and the names of the steps in the menu are
  those of the history `param/0` while the FaceGen Editor is shown.
- `Slider.svelte` is the part `facegen/slider` of the property grid: a byte, shown as the value that the game makes of it.
- `shared.svelte.ts` keeps what the tools were set to for each project, also while they are closed.
- In `facegen/face` the groups are open at first, so `open` holds the closed ones.

## Different on purpose

- A slider has a field beside it for the value of the game, where C# needs Ctrl and a click.
- The problems are asked for again after each edit, once they were looked for.
- "Create Face" is a button at the end of a missing face's line, not only in its menu.

## Navigation and preview

- In the Param Editor, **Jump → Open in FaceGen Editor** opens a face row directly or follows a
  character's `npcPlayerFaceGenId`. A direct jump keeps the selected row when two faces share an ID.
  The editor checks the source again before following a character's reference. A negative ID means no face. The menu is hidden when the editor
  is disabled. Returning to the Param Editor through References keeps the character row selected.

- The viewport with its menus and filters, the choice of the body, the Animation Browser, the Character Preview and "Dress":
  visual-facegen-viewport.

## Tests

`cargo test -p ed-facegen`, `pnpm vitest run src/editors/facegen`, and `e2e/visual-facegen-ui.spec.ts` with
`tests/fixtures/ui_project` (`UPDATE_FIXTURES=1 cargo test -p ed-facegen the_project`): a face is found, edited, given to a character,
varied, saved to a library, taken from it as a new one, and the regulation is saved. The rows are made up.

Nothing was compared with the running C# program, and no regulation of a real game was opened.

## To check with real files

- The groups and names of the fields are those of the character creator, for Elden Ring and Dark Souls III.
- A face changed here looks as expected on an NPC in the game after a save.
- A face saved from one game and imported into another looks alike.
