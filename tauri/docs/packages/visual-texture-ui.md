# visual-texture-ui: the Texture Editor

`ed-texture/src/lists.rs` and `ui/src/editors/texture`: the containers, their TPFs and textures, the viewer, the properties, and the tool
Data Transfer. C#: `Editors/Texture Viewer/{GUI,Tools}`. What opens, changes, imports, exports and saves is in the rest of `ed-texture`
([visual-texture-core](visual-texture-core.md)).

## Where

- `lists.rs`: `texture/files` with a category of the game, `texture/tpfs` and `texture/textures`, each with the view and its search as
  arguments; which categories a game has; the formats that an import can make.
- `ui/shared.svelte.ts`: `useTextures`, which every panel and tool calls. What a project keeps while no panel shows it (zoom, category, the
  import or export on its way, and how the last one went) is in `Shared`.
- `ui/FileList.svelte` opens the container of its view, and has the shortcuts for the export and the zoom.
  The container list's Aliases menu restores the option to truncate long aliases. Hover over a shortened alias
  to see its full name. With truncation off, the general word wrap setting decides whether a long name takes several lines or stays on one line.
- `ui/Picture.svelte`: a scroll area as large as the zoomed texture, with a canvas on the part that is on screen. `ui/zoom.ts` has which part and
  mip level that is. `children` lie over the whole texture and get the zoom: the layouts of icon sheets go there.
- `ui/transfer.ts`: import and export, for the menus, the buttons and the tool. `ui/Transfers.svelte` below the viewer shows how they go.

## Different on purpose

- The viewer reads only the part on screen, in the mip level that fits. So a sheet of 8192 pixels scrolls as fast as a small one. One can also
  look at a single mip level, slice or face of a cube, which C# can't.
- What is transparent has squares behind it.
- The zoom goes from 10 % to 1000 %, and the pixel under the pointer stays there while the picture is larger than the panel.
- A container is opened with a click, with its progress in the list of TPFs. One that can't be read says why there, with a button to try again.
- Import and export have their progress below the viewer and can be stopped. C# shows a window over everything.
- Without an export folder an export asks for one. C# only writes to its log that there is none.
- What can't be done is grey in the menus and says why, such as TPFs of a console.

## Left to others

- The layouts of icon sheets, their cells and the import of icons: visual-texture-layout. Scaleform movies: visual-texture-gfx-ui.
- An encoder on the graphics card: there is none here, so its options are not on the page.

## Tests

`cargo test -p ed-texture --test ui`, `pnpm vitest run src/editors/texture`, and `e2e/visual-texture-ui.spec.ts`, which goes from opening a
project over the viewer, its zoom, an import, a copy and its undo, and an export as PNG to the saved container, with `tests/fixtures/ui_project`.

Nothing was compared with the running C# program, and no texture of a real game was opened.

## To check with real files

- The lists of an installed game are as in the C# program, in each category, also with "Show Low Detail Files" and the aliases.
- `/menu/hi/01_common.tpf.dcx` of ER: scrolling and zooming in the large sheets is smooth, and the picture sharp at each zoom.
- A cubemap and a map's `.tpfbhd`: levels, faces and colours are right.
- Replace a texture, save, and look at it in the game.
