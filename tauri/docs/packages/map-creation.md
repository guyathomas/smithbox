# Create and Prefabs

The Map Editor offers three ways to create new objects. Pick the destination map first. An entry in a companion file belongs to that file's node. A placement point is in world space and is converted to the target map's coordinates when the copy is made.

- **Create** lists the MSB classes, loaded file parents and supported Dark Souls II param rows. MSLD edges go under the chosen area. The map must still contain the exact target when the command runs.
- **Mass Create** filters the project's character or asset files. Low-detail asset variants share their original model. Use the preview to check the order of the parts, row length, grid height, spacing and gap. The worker creates a copy for every match and checks the destination before adding them all in one history step.
- **Create at Point** uses an editable part or region template. Start from defaults or copy a selected object of the same subtype. A template has its own property undo and redo controls. Pick a surface and click the marker again to place a copy. Click elsewhere to move the marker, or set its coordinates in the tool. Escape cancels picking. Height, random rotation on each enabled axis, automatic naming and repeated placement are independent. Changing a template leaves its previously placed copies alone.

The Create panel restores the last Part, Region, Event or Light choice. When old settings select more
than one category, the editor looks for Light first, then Region, Event and Part, as in `CreateAction.cs`.
If the target has no entries of that type, the first available category is shown. Selecting a file-specific
category such as a fog volume keeps the preference for the next map.

## Prefabs

Choose parts, regions or events and export them to a named project file under `.smithbox/MSB/Prefabs`. Tags are comma-separated. Export keeps references between the selected objects of each map, clears those to objects outside the selection and disambiguates names before combining maps. The entity ID and entity group switches apply to the exported copies.

Choose a library file by name or tag, or inspect an external JSON file. Review the object list before importing. The prefix, placement orb and ID settings apply to import. An incompatible game, a changed file or a changed destination requires a new selection. A new import gets unique names and keeps its own internal references. Undo removes that import without changing the library. Removing a project prefab moves it to the project's backup folder. External files are read-only. The library skips linked folders.

## Checks

Run `cargo test --locked -p ed-maptools --lib --test creation --test prefab`. The placement expectations come from `parity-app/Generators/MaptoolsCreate.cs`. The prefab fixtures use the original editor's JSON envelope and an embedded MSB for each of the ten supported project types. Set `SMITHBOX_PREFAB_ROUNDTRIP` to an empty scratch output directory during the codec test, then use that same directory with the `MaptoolsPrefab` C# generator to check that the original editor imports the Rust files.

Use `ui/e2e/map-creation.spec.ts` and `ui/e2e/map-prefab.spec.ts` for the controls. With installed games, check a map with several light files, a large character grid, a rotated map offset, repeated placement over uneven terrain and references in a multi-map selection.
