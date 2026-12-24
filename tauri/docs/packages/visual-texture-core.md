# visual-texture-core: the backend of the Texture Editor

For the agent that writes it. Not started on 2026-12-23. It creates the crate `ed-texture`, with its line in `headless::register`: the whole
backend but the lists, the shoebox layouts and the GFX mode. Those are `visual-texture-ui`, `visual-texture-layout`, `visual-texture-gfx-ui` and
`renderer-icons`, so its commands and types must let their panels work. `ed-material` is built the same way and is the model for it.

Read `map-visual.md` §1 and `map-visual-2.md` §1 whole. They have the features, the rules and the files that must stay compatible.

## What to port

`src/Smithbox.Program/Editors/Texture Viewer/`, about 3,400 lines: `Data/{TextureBank, TextureData, TextureVanillaCompare}`,
`Actions/{TextureActions, TpfActions}`, `Enums/`, `Framework/TpfCommands`, `Tools/{TextureImport, TextureExport, TextureExportModal}`, and the state in
`Framework/{TexViewHandler, TexViewSelection, TexCommandQueue}`: the views and what each has selected, because `Editor::reveal`,
`Editor::navigate` and the histories need them (as `edit_core/views.rs` in `ed-param`). `JSON/` is one file that is all comment. Read `GUI/*.cs` and
`Renderer/Texture Manager/Shoebox/` for what they need, without porting them.

## Bank

- A part of the project. Which containers there are comes from `sb-project` (`FileKind::Textures`, `FileKind::PackedTextures`).
- One document for each container, found by its **path**: Elden Ring has the same names in `/menu/hi` and `/menu/low`. The link
  `texture/view/<file>/<texture>` has only a file name, and C# takes the first container with it, then the first packed one. So a lookup by name is
  needed too.
- An id for each TPF and texture, the same after undo. Containers are read when they are opened, in a task.
- Console textures get a DDS header for display and export (`sb_texture::get_dds_bytes`) and can't be edited (`is_editable`).

## Saving

- Read the binder again from the disk and put only the edited TPFs in, as `ed-material/src/bank/saving.rs` does, and apply added, removed and
  renamed ones. C# writes the binder it has held in memory since it was opened (`BinderContents`, at the end of `TextureBank.cs`).
- A loose TPF directly. `tpfbhd` and `tpfbdt` as a pair: `SaveFiles::write_pair` in `sb-edit`.
- Unlike other editors this one has no "Allow Unmodified Save" and no "Allow Automatic Save". Every save writes all edited containers and nothing else.
- Four tools of the Map Editor and the MCP tools save containers of their own through `BinderContents` and then call `NotifyContainersSaved`. They
  need a public way to do that here, and an event that scenes and icons listen to.
- Shoebox layouts and movies are saved with the containers and count as unsaved. Later packages port them, so leave a way for them to join.
- "Copy to Project" and "Copy As" with their rules and messages. C#'s `TextureBank.ProjectFiles` and `IsProjectFile` say which containers the mod folder
  has. That isn't the Rust type `ProjectFiles`.
- This package writes nothing in `<project>/.smithbox`. The settings keep their names (`TextureViewerImport_*`, `TextureViewerToolbar_*`,
  `TextureViewerTwin_ScaleMode`) and are in `sb-settings` already.

## Editing

Every action and command as one step, refusing what C# refuses with its messages, with `assert_undo` for each. The bytes of a texture are
`Arc<[u8]>` in `sb_assets::tpf`: keep it so, and undo steps and snapshots don't copy them. The clipboard is shared between views. A `PropertyProvider`
for what `GUI/TexProperties.cs` lets one edit.

## Pictures

- A `bytes` command for the viewer: a chosen mip and slice, the mip that fits the zoom, and tiles of the full level for sheets of 8k and more, so
  that no answer has hundreds of MB. A small cache by the version of the texture.
- The service `Thumbnails` for `PictureOf::Texture`. Nobody implements it yet. `ed-material/src/scans/previews.rs` opens a container, decodes one texture
  and caches a small picture, which is most of it.

## Import and export

- Import: replace, add, replace matching ones from a folder; sizes, formats, mips and headers with the same defaults and remembered settings. A task
  with progress and cancel, applied as one step, with a message for each file that failed.
- The part for cells of a sheet takes rectangles and files from its caller. Which cells there are comes from the layouts.
- Export: a texture, a TPF, a container, all TPFs or all textures, to DDS, PNG, BMP, TGA, TIFF, JPEG and WEBP, as a task. The user picked the folder, so
  plain writing is right. The name of a texture may hold a path: don't let it leave that folder.

## How to check it

A generator `parity-app/Generators/VisualTextureCore.cs` makes small game and project folders with TPFs, binders and pairs for each game's kind (PS3, PS4, loose,
uncompressed, DCX). Load, edit and save in both and compare the files byte for byte, unpacked where another library compresses:
`ed-material/tests/saving.rs` is the closest example. Not byte for byte, for no fault of yours: BC6H and BC7, imported JPEG files, exported JPEG
and WEBP files (`formats/visual-texture-codec.md`).
