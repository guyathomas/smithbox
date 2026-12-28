// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

/**
 * The regions of a type in the maps of a view
 */
export type RegionType = { type: string, name: string, 
/**
 * All of them are. When only some are hidden, showing the type shows them all.
 */
isVisible: boolean, };

export type RegionsOfView = { 
/**
 * Of the Map Editor
 */
view: number, };

export type ShowRegions = { view: number, 
/**
 * Null for all regions
 */
type: string | null, isVisible: boolean, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'map/regions/types': 'query',
  'map/regions/show': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'map/regions/types': { args: RegionsOfView; result: Array<RegionType> }
    'map/regions/show': { args: ShowRegions; result: null }
  }
}
