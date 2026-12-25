# renderer-icons: the icons beside the fields of params

`ed-texture/src/icons` finds an icon by its number and cuts it out of its sheet. `ed-param/src/references/icons.rs` says which fields have one, and
`ui/src/editors/texture/icon/Icon.svelte` shows it below the field. C#: `IconManager.cs`, `CachedTexture.cs` and `IconIndex.GenerateLayouts`,
and `TextureReferenceHelper` in `ParamFieldDecorators.cs`. The handles, the upload and the reference counts of `TextureManager.cs`
have no counterpart: the page gets the pixels of one icon.

## Where

- `find.rs`: which cell an icon is (`layouts/icons.rs` has the order of the cells), and the text that says where it is from.
- `files.rs`: the TPFs of the icons, which the images of movies share. `mod.rs`: what is kept until something changes, and the commands.
- `grids.rs`: the cells of the DS3 and BB sheets that a mod adds, which no layout describes. `direct.rs`: Dark Souls II, with a file for each icon.

## For other packages

- `texture/icon/picture` with `{ group, prefixes, id }` answers the picture, or no bytes when there is no such icon. `texture/icon/version` is another
  text once an icon can be another one: ask after the events that `Icon.svelte` looks at.
- `Thumbnails` has small ones: `PictureOf::Icon`.
- `Decoration::Custom` with the name `texture/icon` and `{ of, scale }` shows one in any property grid.
- `TexturesSaved` without files means that any texture can be another one.

## Different on purpose

- Icons are there without the Texture Editor, also when the project has it turned off.
- Edits of layouts and textures show at once, before they are saved.
- Reload Icon Sheets reads the files again, but keeps what isn't saved in the Texture Editor.
- An icon of Dark Souls II whose cell is larger than its file shows what there is.
- When a sheet can't be read, the field says why.
- The icons stand beside the project's value only, as the other names of values do.

## Tests

- `cargo test -p ed-texture --test icons` and `--test icons_parity`. The second compares the icon of each number, the cells it hides and the made
  grids with what the C# found, from `parity-app/Generators/RendererIcons.cs`.
- `cargo test -p ed-param --test references icon`, `pnpm vitest run src/editors/texture/icon`, and `e2e/param-ui-fields.spec.ts`.

Nothing was compared with the running C# program. The sheets of the tests are made by them; the layouts of DS3, BB and DS2 are those that come with
Smithbox.

## To check with real files

- ER, `EquipParamGoods` and `EquipParamWeapon`: the icon below `iconId` is that of the item, and its tooltip names sheet and cell. The first one takes
  a moment, because the sheets are large.
- DS3 with a mod that adds a sheet of icons: they show without a layout.
- DS2: the icons of items, spells and effects.
- AC6: weapons and armor, whose names depend on the row.
