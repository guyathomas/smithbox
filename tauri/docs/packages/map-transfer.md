# Transferring map assets

The Map Editor's Data tools include Map Piece Port, Part Transfer and Texture Transfer. A review lists the names to create, the sources considered for missing textures, and any model or texture the scanner could not resolve. The review applies to the current view. A new scan or a change to a source map invalidates an older review.

## Map pieces and parts

Choose an origin in the shared model browser and a destination map. The port understands loose FLVERs and BND3 and BND4 map binders. It follows the game's stem rules, suggests an available number, and rewrites matching names inside the model. The output goes to the project. Publication rechecks the reviewed destination and refuses to replace an existing file.

For a part transfer, open both maps first. Choose parts from the source map, the current selection or a filtered list. Multiple parts using the same model share one port. The transfer reports failures by model. Optional placement uses the viewport orb. The duplicated parts and their changes form a map undo step. Undoing it leaves the copied model files available to the project.

## Packed textures

In games with packed map textures, the scan matches FLVER material paths against TPF headers. The source map or area is preferred when more than one binder contains the name. The user can choose another source and exclude requests or destinations.

Copy opens the destinations in the Texture Editor. When they have pending work the confirmation lists those binders. The approval is tied to document identifiers and revisions. The copy checks live names again and inserts a low-detail companion only with a newly added primary texture. It balances the new files by size, keeps the destination name and ID conventions, and saves changed header and data files together through the Texture Editor. Texture changes have their own history. If a later step fails, the status retains the already published map files and reports the failed step.

## Verification

`MaptoolsAssetTransfer` in the parity project links the C# renamer and scanner. The fixtures cover loose and packed data, including names in different encodings. Run `cargo test --locked -p ed-maptools --lib transfer` and `cargo test --locked -p ed-maptools --test transfer`. The synthetic DS3 project exercises a shared piece, undo and redo, a second port to a fresh number, substituted paths, stale scans, paired texture output and an edit made after save confirmation.

Check original games, large texture archives and the external Oodle library separately. See [To verify](../PROGRESS/to-verify.md).
