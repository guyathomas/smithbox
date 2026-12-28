# Map properties

The Properties panel shows the selected objects, their fields, references and connections, and a comparison with the game. Its C# counterparts are `MapPropertyView`, `MapMsbPropertyView`, `MapPropertySections` and `MapVanillaCompare`.

- `ed_map::properties` registers the `map/entity` provider for the shared property grid. `map/properties/info` supplies the summary. The provider and summary watch the map and the documents that own the selected fields.
- `ui/src/editors/map/ui/Properties.svelte` hosts the summary, grid and related information. `Field.svelte` and `PropertyInfo.svelte` render the map-specific controls. `sb-core/src/props/search.rs` implements field search, including `val:`.
- For Dark Souls II, a generator and its location can share a grid. The location supplies duplicate columns. The provider looks up annotations in the source param, prefers merged metadata for paired rows and watches both param documents. Padding visibility follows the map field list setting.
- A numeric flag appears as a checkbox only for 0 and 1. Other values stay editable as numbers. Enemy scale is fixed. Objects of different types can be renamed together when every object has a writable name. The field grid requires one object type. Edit param rows individually.
- Copy Position, Rotation or Scale to keep it in Smithbox settings for other objects. The clipboard commands copy and paste vector text. A mixed value cannot replace a saved vector.
- The options menu shows or hides selected objects, reveals them in Map Contents and frames them in the active camera. Each map view remembers its own camera.
- Comparison shares a pending read with Map Contents and Map Data. A failed read offers Retry. Reference lists show a destination once with the names of all fields that point to it.
- Use Rename to change an entry name. The preview counts affected fields and distinct referring objects in each map. Updating references is optional. Name changes and their effects on selection groups share a history step. Editing a community name directly writes the project list. Region shape changes keep the previous dimensions and children for undo.
- `properties/related` resolves connections, placement bases and framing. `properties/masks.rs` handles asset masks. See [Map Data and tools](map-data-tools.md) for shared editing behavior.

## Checks

Run `cargo test --locked -p ed-map --test page --test param_links --test generators` and `cargo test --locked -p sb-core --test props`. From `ui`, run `pnpm exec vitest run src/editors/map/properties.test.ts src/editors/map/ui/viewports.test.ts`. The tests use synthetic maps. G86 and G100 in [the verification list](../PROGRESS/to-verify.md) cover installed game files.
