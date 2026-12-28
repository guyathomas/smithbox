# visual-texture-core: the backend of the Texture Editor

Crate `ed-texture`: the containers with textures, their edits, properties, pictures, import and export. The lists, the layouts of icon sheets and the
Scaleform movies are `visual-texture-ui`, `visual-texture-layout`, `visual-texture-gfx-ui` and `renderer-icons`. C#: `Editors/Texture Viewer/`
without `GUI/`.

## Where

- `bank`: `TextureBank`, a part of the project. Each open container is a document, found by its **path**. Each TPF and texture in it has an id that
  stays when it is renamed, or deleted and back. Opening, saving, copies, and `VanillaTextures`, the comparison with the game's.
- `edit`: `EditTextures`, the one action, which is a list of changes; the names; and `TextureViews`, what each view shows.
- `props`: the property provider. `pictures`: what the viewer shows, and the service `Thumbnails` for `PictureOf::Texture`.
- `transfer`: import, cells of sheets, export.

## Commands

| Command | What it does |
|---|---|
| `texture/container/open` | Task: opens a container, for whoever wants it without a view |
| `texture/container/state`, `texture/tpf/textures` | The TPFs of an open container; the textures of a TPF |
| `texture/container/compare`, `texture/container/statuses` | Task that compares with the game's; the colours of TPFs and textures |
| `texture/container/{copy-to-project, copy-as-problem, copy-as}` | "Copy to Project"; what is wrong with a name; "Copy As" |
| `texture/views`, `texture/view/state` | The open views; what one shows |
| `texture/view/{open, close, activate, select-container, select-tpf, select-texture}` | Edits of the views, no undo steps |
| `texture/view/read` | Task: opens the container that a view shows |
| `texture/tpf/{add-empty, duplicate, delete, name-problem, rename}` | Edits, one step each; what is wrong with a typed name |
| `texture/entry/{duplicate, delete, copy, paste}` | The same for a texture. The clipboard is shared by all views |
| `texture/import/{replace, add, replace-folder}` | Tasks: images as textures |
| `texture/export` | Task: a texture, a TPF, or all of a container |
| `texture/image/info`, `texture/image/pixels` | Tasks: the levels and slices of a texture; a part of one as `Bytes` |

The link `texture/view/<file>/<texture>` shows a texture in the active view. The container is found by the name of its file: the first one with it, and
then the first packed one.

## For the interface packages

- Selecting a container doesn't open it. When `texture/view/state` has a `container` without a `doc`, run `texture/view/read`: it selects the first texture,
  or the one a link asked for.
- `texture/container/statuses` with `missing` needs `texture/container/compare`, and then has to be asked again. A save makes it `missing` again.
- Property grid: source `texture/texture`, the texture as the only object, and the view, which then follows the edits.
- A picture for the viewer: ask for the parts that are on the screen with `level: null` and the zoom, and it takes the smallest level that is
  sharp. Places and sizes are in pixels of the largest level. The answer is five little-endian u32 (level, x, y, width, height, in pixels of that level) and
  then RGBA. One answer has at most 4096 pixels in each direction. The last decoded textures are kept, 256 MB of them.
- `texture/export` with `Viewed` answers with `exists` when the file is there: ask the user and send it again with `overwrite`.
- Import takes its options from the settings `TextureViewerImport_*`, so save them before the call.
- What a command refuses in a loose TPF or one of a console is an error. `editable` and `kind` say which entries of a menu to show.

## For other packages

- `SavedWithTextures` is the service for the layouts and movies: loaded, saved, marked and unloaded with the containers.
- `import_cells` puts images into rectangles of sheets, and `more` adds the actions of the layout to the same step.
- `pending_file(project, doc)` is for tools of other editors that change a container and save it themselves.
- The event `textures-saved` has the paths of the containers that were written. Scenes and icons reload them.
- `containers`, `container_named`, `open`, and `TextureBank::{find, tpf, texture}` read; `EditTextures` changes. The bytes are `Arc<[u8]>`, so
  steps and snapshots don't copy them.

## Saving

An edited binder is read again from the disk. Only edited TPFs are written anew, all else keeps its bytes. What another program changed or added
meanwhile stays. A `.tpfbhd` and its `.tpfbdt` are written as a pair. Every save writes all edited containers and nothing else.
If an entry to be retained disappeared or was renamed while the binder was open, saving reports a conflict and
preserves the external change. Importing into a mixed binder takes its folder and extension from a TPF. Metadata
entries remain untouched. Split binder reads hold both paths together until the two buffers have been copied.

## Different on purpose

- A TPF that can't be read is shown as such and kept as it is. C# doesn't open the container.
- An import that leaves the texture as it was is no step.
- An export can't leave its folder, whatever the name of the texture is, and two with one name don't overwrite each other.
- A link finds a texture in any TPF of the container. C# looks in the one that is named like the container, or in the only one.
- A picture is never enlarged for a thumbnail.

## Compared with C#

Generator: `parity-app/Generators/VisualTextureCore.cs`. Projects of DES, DS1, DS1R, BB and ER with loose TPFs, binders and packed pairs: what is loaded, how it
compares with the game's, about 500 random edits, imports, undos and redos with the selection after each, the messages for names, copies, and the
saved files byte for byte when unpacked. The images are BC1, BC3 and RGBA8, as encoders for BC7 and BC6H give other bytes.

`Flags1` 2 and 3 pack a texture with DCP or EDGE. C# can't write EDGE, so that isn't compared.

## To check with real files

- ER, `/menu/hi/01_common.tpf.dcx` (a sheet of 4096 x 2048 or more): show it, zoom in and out, replace a texture, save, start the game.
- A map's `.tpfbhd` of DS3 or ER: change one texture and look at it in the game.
- DS1 (PTDE) unpacked, DS1R, and DES with its two copies of each file.
- BB or DES: textures of the consoles look right and are exported right.
- Export all textures of a large container, and import a folder of PNGs into BC7.
