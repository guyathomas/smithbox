# Asset and object variants

Select one or more placements of the same asset in the Map Editor and choose Make Variant from the context menu or Variant tool. The Model Editor opens the same form for the active asset. Elden Ring and Nightreign use AEG binders. Armored Core VI uses environment geometry. Dark Souls Remastered, Bloodborne, Dark Souls III and Sekiro use object binders.

The suggested ID accounts for companion files and reserved param rows. You can enter a different ID or use a project group. The plan lists files, accessible materials, texture sources and eligible parameter rows. A copy can share the original materials or fork selected ones. A copied object keeps the embedded textures needed by shared materials. Optional external textures are taken from the source preferred by the project.

## Saving and undo

Making a variant writes a new model and the selected companion files. The project records the family, the materials it owns and the original locations of its copied textures in `.smithbox/Project/Asset Variants.json`. Both editors read the same file. A damaged or concurrently changed record blocks publication. The tool checks the plan again on apply, tries all editor changes before writing, and reserves the new destinations together. An interrupted group commit moves already installed files to backup.

The optional changes to selected MSB parts, copied param rows and new materials are editable in their respective histories. Save the affected editors before testing in the game. Switching between a source and its variants changes only the selected parts. Undoing a switch leaves the new files available.

Tint edits affect a forked material. A texture colour shift starts from the original each time, writes the main and low-detail copies and refreshes the texture bank. Reset restores the original colour. Undo checks the current files before replacing them. Bloodborne can copy console textures and tint materials. Colour Shift is disabled for its textures.

## Checks

- `parity/Generators/MaptoolsAssetVariant.cs` runs the C# object and geometry fork code. The tests compare wrapper names, material and texture references, and packed bytes.
- `parity-app/Generators/MaptoolsVariantColour.cs` produces 640 pixel cases and a DDS. The DDS comparison allows two levels of error in each decoded channel.
- `cargo test --locked -p ed-maptools --lib --test variant` checks source lookup, publication, history, copy and switch behavior and stale edits. Run `cargo test --locked -p sb-project --lib new_companions` for group publication failures.

Retail checks should include a multi-material model, a regulation row and a collision file. Confirm the copy in the Model Editor and after reopening the map in both applications. Check that its original still uses its own materials and that undo writes the old texture data back.

`ui/e2e/map-variant.spec.ts` opens the tool from the contents tree, makes a game-checked copy, switches to the original and undoes both changes. It checks both files on disk.
