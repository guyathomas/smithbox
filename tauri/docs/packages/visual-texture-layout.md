# visual-texture-layout: the layouts of icon sheets

`ed-texture/src/layouts` and `ui/src/editors/texture/layout`: the named cells that the menus of a game cut their icons from. C#:
`LayoutEditor*.cs`, `LayoutGeometry.cs`, `IconUsage.cs` and the cell parts of `TextureImport.cs` in `Editors/Texture Viewer`, and
`Renderer/Texture Manager/Shoebox`.

## Where

- `document.rs` keeps every byte of a `.layout` file that no edit touches. `layout.rs` has its atlases and cells, `geometry.rs` free places, names
  and checks.
- `bank.rs`: `LayoutBank`, a part of the project. A `.sblytbnd` lies beside its TPF; for DS3 and BB the layouts come with Smithbox, and an edited
  one goes to the project's folder Icon Layouts. They are loaded, saved and unloaded with the textures (`SavedWithTextures`).
- `edit.rs`: which cells a view has selected, and `EditLayout`, the action of every edit. `cells.rs`: images into cells, and new cells for images,
  in one step with the pixels. `twin.rs`: the sheet in low resolution.
- `icons.rs`: which cell is the icon of a param's field, and which rows show a cell.
- `ui/…/layout/Overlay.svelte` lies over the picture, `Layout.svelte` is the panel. The tool Data Transfer has the cells too.

## For other packages

- **renderer-icons:** `LayoutBank::icons(group, prefix)` gives the cells by number; the first one with a number is the one that counts. The
  grids that the C# makes for DS3 and BB sheets without a layout are not here yet.
- **visual-texture-gfx-ui:** the tool that injects an item icon takes `cells::plan` and `NewCells`.

## Different on purpose

- Undoing the removal of a cell restores the file to the byte. The C# puts in a line break that wasn't there, or the cell behind a comment.
- A file that can't be kept as it is can be looked at but not changed, and says why.
- When a new image is too large for any sheet, the sheet isn't left grown to 8192 pixels.
- Cells that are generated or made from images are all selected afterwards.
- The original size and "Half" are set only on cells that have them.
- Undoing "Create Layout" after a save takes the file out of the binder again.
- "Used By" follows edits of the params, so it needs no Refresh.
- If the layout changes while new cells are being encoded, nothing is applied, and it says so.
- The panel is a tab beside the properties, so that the viewer keeps its width.
- The status of an action is below the viewer, with that of imports and exports, and an import can be stopped.

## Tests

- `cargo test -p ed-texture --test layouts` and `--test layouts_parity`. The second compares free places, names, checks and the text of files after
  edits with what the C# did, from `parity-app/Generators/VisualTextureLayout.cs`.
- `pnpm vitest run src/editors/texture`, and `e2e/visual-texture-layout.spec.ts`: a cell dragged on the picture, undo, a cell drawn, an image in it,
  the cells copied to the low sheet, and all four files saved.

Nothing was compared with the running C# program, and no layout of a real game was opened.

## To check with real files

- ER, `/menu/hi/01_common.tpf.dcx`: the cells of each sheet are on their icons, also zoomed in and out, and scrolling stays smooth with "Show names".
- Move a cell, save, and look at the icon in the game. Then insert an image as a new cell, give its number to an item, and look at that.
- "Copy to Low Sheet": the icon in the game's quick menu, which takes the low one.
- DS3 or BB: the layouts that come with Smithbox are found, and an edited one is in the project's Icon Layouts and is used by the C# program too.
- With params loaded, "Used By" names the rows that show the icon, and a click goes there.
