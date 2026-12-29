# maptools-asset-transfer: parts, models and textures from another map

The Map Editor has one Transfer window with Parts and Textures tabs. It uses the active map by default.
**Choose the destination map and texture binders** exposes the destination controls from
`ui/src/editors/maptools/transfer/`. The Rust commands live in the `asset_transfer` and `transfer` modules of `ed-maptools`.
C#: `Tools/{Map Piece Port,Texture Transfer,Part Transfer}/*`.

## Where

- `names.rs`: how the files of map pieces and of map textures are named in each game.
- `port.rs` and `rename.rs`: a copy of a map piece under a free number in the folder of another map. The name is replaced in the binder and
  inside of its files.
- `scan.rs`: which textures the models use that the binders of the map (`m30_0000.tpfbhd` and so on) don't have, and which other binders do.
- `apply.rs`: copies textures into the smallest of the map's binders and saves them.
- `parts.rs`, `textures.rs`, `pieces.rs`: the commands `map/part-transfer/*`, `map/texture-transfer/*` and `map/piece-port/*`.

## For other packages

- **maptools-browsers-validation** opens `PortDialog.svelte` from `maptools/browsers/Models.svelte` for a foreign
  piece when the user enables the prompt. `map/piece-port` checks the selected pieces belong to one map. It rechecks
  the selection and document versions before assigning the new model. Port waits for validation of the number
  currently shown, so an earlier suggestion cannot replace a number the user has just entered. The separate Map Piece Port tool in
  `maptools/transfer/Transfer.svelte` lets the user copy a model without assigning it.

The Parts tool refuses an empty preview. If a valid transfer later fails to stage every model, the requested
texture copy can still proceed after the maps and review are checked again. This follows `FinishParts` in C#.
Porting a single model stops when its file cannot be created.
- **maptools-asset-variant**: `rename::{rename, replace_stem}`.
- `ed_texture::bank::StoredTpfs` reads TPFs out of a container without opening it, and `ed_texture::edit::add_copied_tpfs` adds them to others.

## Placement and model registration

The two destination modes stage new files before applying the map edit. They check the reviewed document versions
and destination names again. If the map edit fails, the new files go to a backup. A successful transfer registers
the copies in the project locator and any open Model Editor bank. Undo reverses the map edit and keeps the files.
Texture overwrite confirmation applies to the reviewed binder and document revision. A later edit requires a new review.
With **Move to the placement orb** enabled and a viewport open, the centre of the copied parts moves to the orb.
The parts keep their relative positions and orientations. A single undo reverses the map changes and leaves the copied
model files available. `tests/transfer.rs` checks registration, placement and undo across both command families.

## Different on purpose

- Copied textures are a step of the Texture Editor, so Undo there takes them back. In C# they have to be deleted by hand.
- The smallest binder is that with the least data of textures, not counting the compression. C# counts the compressed files.
- A copied TPF is compressed again, so its bytes can differ. Its textures don't.
- Copies of parts refer to each other where the originals did, as with Duplicate. The new names are followed by these references.

## Tested

`tests/asset_transfer.rs`: scans of made-up files of Dark Souls III and II and renamed map pieces against the C# code
(`parity-app/Generators/MaptoolsAssetTransfer.cs`), and whole transfers in a made-up project. `asset-transfer.test.ts` tests the pages and
the dialog, `e2e/map-asset-transfer.spec.ts` a transfer of parts and one of textures. `tests/transfer.rs` covers
model registration, selection changes, file conflicts, undo, texture destinations and overwrite approval.

## To check with real files

G92 in [what is to verify](../PROGRESS/to-verify.md).
