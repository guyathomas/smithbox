# maptools-asset-transfer: parts, models and textures from another map

Crate `ed-maptools`, module `asset_transfer`, and `ui/src/editors/map/asset-transfer/`: the tool Transfer with the tabs Parts and Textures.
C#: `Tools/{Map Piece Port,Texture Transfer,Part Transfer}/*`.

## Where

- `names.rs`: how the files of map pieces and of map textures are named in each game.
- `port.rs` and `rename.rs`: a copy of a map piece under a free number in the folder of another map. The name is replaced in the binder and
  inside of its files.
- `scan.rs`: which textures the models use that the binders of the map (`m30_0000.tpfbhd` and so on) don't have, and which other binders do.
- `apply.rs`: copies textures into the smallest of the map's binders and saves them.
- `parts.rs`, `textures.rs`, `pieces.rs`: the commands `map/part-transfer/*`, `map/texture-transfer/*` and `map/piece-port/*`.

## For other packages

- **maptools-browsers-validation**: `PortDialog.svelte` asks for the number of a map piece's copy and makes it. Give it `folder`, `piece`, `map`
  and `ondone`, which gets the name of the new model for the selected parts. Nothing opens it yet.
- **maptools-asset-variant**: `rename::{rename, replace_stem}`.
- `ed_texture::bank::StoredTpfs` reads TPFs out of a container without opening it, and `ed_texture::edit::add_copied_tpfs` adds them to others.

## Different on purpose

- Copied textures are a step of the Texture Editor, so Undo there takes them back. In C# they have to be deleted by hand.
- The smallest binder is that with the least data of textures, not counting the compression. C# counts the compressed files.
- A copied TPF is compressed again, so its bytes can differ. Its textures don't.
- Copies of parts refer to each other where the originals did, as with Duplicate. The new names are followed by these references.
- "Move to the placement orb" is left out until the viewport is there (`map-scene`).

## Tested

`tests/asset_transfer.rs`: scans of made-up files of Dark Souls III and II and renamed map pieces against the C# code
(`parity-app/Generators/MaptoolsAssetTransfer.cs`), and whole transfers in a made-up project. `asset-transfer.test.ts` tests the pages and
the dialog, `e2e/map-asset-transfer.spec.ts` a transfer of parts and one of textures.

## To check with real files

G92 in [what is to verify](../PROGRESS/to-verify.md).
