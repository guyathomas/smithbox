# map-properties-ui: the properties in the Map Editor

Crate `ed-map`, module `props`, and `ui/src/editors/map/ui/`. The panel Properties: what an object is, its fields, and what it is connected to. C#:
`MapPropertyView`, `MapMsbPropertyView`, `MapPropertySections`, `MapVanillaCompare`.

## Where

- Rust `props` is the property provider of the target `map` and the queries of the parts around the grid.
- `sb-core/src/props/search.rs` is the search of fields (`val:` and the rest). It was the Model Editor's, and both use it now.
- `ui/Properties.svelte` is the panel. `Summary` is its top, then the grid, then `Links`, `References`, `Connections` and `Compare`.
- `ui/parts/` has the widgets of single fields: shape, light atlas, asset masks, and what a field says about itself.

## What to know

- The box of a `PropertyGrid` needs `overflow: auto`. Without it the grid covers what is below.
- The reference fields of params, texts and other maps come from `MapData`, which the session now loads with the first map. Before, it was never loaded,
  so the names of objects had no aliases from params.
- A community name that is saved while a rename is unsaved belongs to the new object name.
- "Update references when renaming" is a setting. Without it the references keep the old name, and the save check names them.

## Left for others

- `map-scene`: Frame, View From Here.
- `maptools-query-massedit`: Search for the value, Add to Property Filter.
- Connecting back from the other map, and Add Light Atlas Entry from the panel.

## Tests

`cargo test -p ed-map --test props --test param_links`, `cargo test -p sb-core --test props`, `pnpm vitest run src/editors/map/properties.test.ts` and
`e2e/map-properties.spec.ts`, on made-up maps. No file of a real game was used.

## To verify by hand

G86 in [the list](../PROGRESS/to-verify.md).
