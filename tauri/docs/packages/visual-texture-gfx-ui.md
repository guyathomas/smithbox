# visual-texture-gfx-ui: the Scaleform movies of the menus

`ed-texture/src/movies` and `ui/src/editors/texture/movie`: the `.gfx` files of a game's menus, looked at and edited in the Texture Editor. C#:
`MovieView*.cs`, `MovieScene.cs`, `MovieImages.cs`, `MovieActions.cs`, `ScaleformConfigurationTool.cs` and `ItemIconInjectorTool.cs` in
`Editors/Texture Viewer`.

## Where

- `movie.rs` and `commands.rs`: a movie as a document, and what a view shows. A view has a mode, textures or movies, and keeps the selection of both.
- `scene.rs`: the instances at a frame of the movie, with the frames that the user chose for sprites. `details.rs`: everything about one instance.
- `edit.rs`: `MovieEdit`, every edit of an instance, its character or a label. `change` works it out, and the action swaps the tags.
- `bank.rs` and `images.rs`: which cell or texture an image name of a movie is. `config.rs`: the user's substitutes, in the project's file
  `Scaleform Configuration.json`, which the C# program reads too.
- `icons.rs` and `injector.rs`: an item icon on a sheet and in the movies that show icons, in one step.
- `ui/…/movie/scene.ts` has what the stage works out by itself: what is under the pointer, and what moves along in a drag. `draw.ts` draws it on
  a canvas. `movie/panels` shows either the textures or the movies in each panel of the editor.

## For other packages

- **visual-scaleform-reloader** (wave 6): the reloader and its tool are not here. `icons.rs` knows which movies there are.
- `TextureViews::refresh` tells all views that images can look different.

## Different on purpose

- Switching the mode keeps what was selected in the other one.
- An edit names its step, so Undo says what it takes back.
- A drag starts after 3 pixels, so that a click doesn't move anything. Escape takes a drag back.
- The image files are read once, until Reload Images.
- A click on an image shows it below the list, not in the tooltip. The path of an instance can be selected as text, instead of copied by a right-click.
- The search of the display list opens the branches that match.
- Alignment and labels are lists to choose from.
- The Item Icon Injector is offered for every game with movies, and says when no movie has icon pages.
- A color that can't be read changes nothing.

## Tests

- `cargo test -p ed-texture --test movies` and `--test movies_parity`. The second compares scenes, edits, substitutes and injected icons with what
  the C# did, from `parity-app/Generators/VisualTextureGfxUi.cs`.
- `pnpm vitest run src/editors/texture/movie`, and `e2e/visual-texture-gfx-ui.spec.ts`: an image dragged on the stage, undo, keys, a substitute, a
  text, and the saved movie.

Nothing was compared with the running C# program, and no movie of a real game was opened: the movies of the tests are made by them.

## To check with real files

- ER, `/menu/01_000_fe.gfx`: the stage looks like that of the C# program, also at other frames, and dragging stays smooth.
- Move something, save, and look at it in the game.
- A substitute for an image that the game puts in itself is still there when the project is opened again, and the C# program shows it too.
- Item Icon Injector: a new icon with a number that no sheet has, given to an item, shows in the inventory and in the quick menu.
