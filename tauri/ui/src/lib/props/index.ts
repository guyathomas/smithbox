/** The property grid of every editor (tauri/docs/architecture/ui.md §8). `sb-core::props` is its other half. */
export { default as PropertyGrid } from './PropertyGrid.svelte'
export { defineParts, type PartProps, type Place } from './parts'
/** For lists that edit values in columns of their own: a field for one value, and what it needs. */
export { GridEdits } from './grid.svelte'
export { default as Value } from './Value.svelte'
