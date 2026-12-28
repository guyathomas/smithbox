# Map Data

Open Map Data from Map Contents to inspect the current map. The overview counts placements and models, lists unused IDs, shows duplicates and offers to restore removed entries when the comparison map is available. Choosing a category and type opens a paged table. Search in the sidebar narrows the available categories and types. Search in the table filters entries.

The Rust module `ed_map::data` reads the live map, including changes made in other panels. The panel and the column editor live in `ui/src/editors/map/data`. The C# counterparts are `MapDataView`, `MsbCategories`, `MsbCategoryView`, `MsbEntryColumns` and `MsbEntryView`.

## Commands

| Name | Result |
|---|---|
| `map/data/info` | Current map, category and type counts, selection, class to follow and comparison state |
| `map/data/overview` | Counts, issues, IDs and models |
| `map/data/table` | Columns and a page of rows after filtering and sorting |
| `map/data/set` | One undoable change to the clicked object or selected objects of the same class in this map |

## Table behavior

- Column preferences use the full C# type name. Apply saves the chosen field paths and their order.
- The index column keeps the original order within the class through filtering and sorting. Numeric vectors sort by component. Empty values come last. Read-only cells use the display precision of the C# table. Editable cells keep the value needed to round-trip the field.
- Lights, atlases, probes, invade points, multiplayer walls, fog volumes, area limits, edges and asset configurations use the companion objects loaded with the map. The table enables edits only where the action can write the field.
- Routes and layers remain in the MSB. A row with a null object ID can be inspected and copied. Its index never acts as a selection or edit target.
- The Nightreign overview compares each variation with the lot results that select the small base. It flags empty variations and variations without a lot result. Random appearance counts show the enabled slots out of 100 and distinguish an absent row from a row that never places its objects.

## Checks

Run `cargo test --locked -p ed-map --lib data::` and `cargo test --locked -p ed-map --test map_data --test page`. The fixtures in `tests/fixtures/map-data` come from `parity-app/Generators/MapData.cs`. They cover the C# category and column definitions and number formatting. The integration tests cover selection, order, read-only rows, companion editing and undo. The browser test is `ui/e2e/map-data.spec.ts`.

For checks on game files, see G87, G100 and G119 in [the verification list](../PROGRESS/to-verify.md).
