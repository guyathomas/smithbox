# Map properties, data, search, mass edit and selection

The Map Editor starts its project metadata load before it publishes the first view. The object IDs used by these panels live in the project, and table column preferences use the full C# type name. Commands are registered in `ed-map` and `ed-maptools`. The headless server and the desktop app use the same registry.

## Editing

- `map/entity` supplies the shared property grid. It uses the game's MSB metadata, including field names and visibility, boolean display, enums, reference destinations and field descriptions. Property search is shared with the Model Editor. A field edit is bound to the objects from the start of typing. Enter or leaving the field commits it and Escape cancels it.
- The summary exposes a community name, rename from model, region shapes, object links and comparison to the game. As in C#, a direct community name edit writes the object's own map list immediately. The write keeps other objects' unsaved renames out of the file so a discard preserves direct edits. A community name already moving with an unsaved rename stays in the map's undo history and is written when that map is saved.
- Open Map Data with the table button in Map Contents. The overview counts models and placements, shows both sides of duplicate IDs, lists unused ID ranges and offers restore for removed entries. The table uses the selected class in one loaded map, even if other maps have entries of the same type. Search includes aliases and displayed values. A selected row applies its change to all selected objects of the same class. Column changes stay in the dialog until Apply.
- Named selection groups are saved with their map. Create, rename, membership and deletion are steps in its history. Deleting the members together with a group checks the reviewed membership again. A group's file stores names. All objects in the map with a given name belong to the group.
- Grid snapping uses the rotation of the chosen grid. Enabled axes round ties to even, with the selected floor axis projected to zero in grid coordinates. AC6 developer names come from the shipped `MSB/AC6/namelist.csv`. The index lookup can be wrong after entries change order. The editor asks before assigning names.

## Mass Edit

Search and preview belong to one project and view. They can be replaced or cleared. The preview stores the planned values, including random draws. Confirmation must name exactly the closed maps that were reviewed. A write claim prevents loads while those files are being updated. Open maps use the current documents and share a single undo step. Closed maps are written to the project using the map writer and backup settings. A partial failure lists which maps were written.

For a live object, applying a plan checks its original ID, type and name, then checks the old values of edited fields. An object replaced by a same-name copy cannot receive its predecessor's pending edit. The final identity and value checks run under the project edit lock. Ordinary search navigation can still use a name to find a moved entry.

## Checks

- `cargo test --locked -p ed-map --test page --test session`
- `cargo test --locked -p sb-maps -p ed-maptools --test query_core --test query --test selection`
- `cargo test --locked -p ed-maptools --lib`
- From `ui`, run `pnpm check`, `pnpm exec vitest run src/editors/map` and the Playwright map specs after building the headless server and `pnpm build:e2e`.

The fixtures exercise synthetic maps. Retail files, native window input, game acceptance and optional data-dependent references have separate checks in [the verification list](../PROGRESS/to-verify.md).
