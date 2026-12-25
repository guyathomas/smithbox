// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { DocId } from '../contract'

export type AddOtherHalf = { 
/**
 * Selects the new row.
 */
view: number, row: number, id: number, };

/**
 * The region of an attach point.
 */
export type AttachRegion = { map: string, name: string, };

/**
 * A row of `SmallBaseAndSpotAttachPoint`.
 */
export type AttachRow = { 
/**
 * Its unique id.
 */
row: number, 
/**
 * The ID with the name.
 */
label: string, 
/**
 * The small tile that it names.
 */
tile: string, entityId: number, 
/**
 * The maps of the project that can have the region, in the order in which they are searched.
 */
tiles: Array<string>, 
/**
 * The region if it is known.
 */
region: AttachRegion | null, 
/**
 * All of the maps were searched, and none has the region.
 */
isMissing: boolean, };

export type ChangeSlots = { row: number, change: SlotChange, };

export type ClonePattern = { pattern: number, target: number, };

/**
 * An ID for a new row in the param of `row`.
 */
export type FreeId = { row: number, id: number, };

/**
 * A row of an item lot param, by its unique id.
 */
export type LotRow = { row: number, };

export type MapPattern = { docs: Array<DocId>, 
/**
 * With its number.
 */
shiftingEarth: string | null, nightlord: string | null, playAreas: Array<PatternRow>, flags: Array<PatternRow>, sites: Array<SiteRow>, 
/**
 * How many rows of `ManualMapPattern` it has.
 */
manual: number, };

/**
 * Every pattern by its ID, with the first name that a row of it has.
 */
export type MapPatterns = { docs: Array<DocId>, patterns: Array<NamedRow>, };

/**
 * A row by its ID and its name, which can be empty.
 */
export type NamedRow = { id: number, name: string, };

export type OfPattern = { pattern: number, };

/**
 * A row with what it says.
 */
export type PatternRow = { param: string, id: number, text: string, };

/**
 * The small base of a site.
 */
export type PlacedBaseRow = { map: string, 
/**
 * What its row is called. Can be empty.
 */
name: string, variation: number, 
/**
 * The project has the map.
 */
isThere: boolean, 
/**
 * How many of its objects only this variation has, once the maps were scanned.
 */
parts: number | null, };

/**
 * The slots of a row, and the row with the others.
 */
export type RandomSlots = { docs: Array<DocId>, param: string, 
/**
 * The unique id of the row.
 */
row: number, id: number, slots: Array<boolean>, 
/**
 * How many rows have its ID. The game uses the first of them.
 */
sameId: number, 
/**
 * The first row with exactly the slots that this one doesn't have.
 */
otherHalf: NamedRow | null, 
/**
 * The next ID that no row has.
 */
freeId: number, };

/**
 * What a row says of a place. A param has only some of the parts.
 */
export type RowPlacement = { 
/**
 * The params that were read.
 */
docs: Array<DocId>, 
/**
 * The row of the attach point that a site names. 0 for another param.
 */
attachId: number, 
/**
 * The row puts a small base there.
 */
isSite: boolean, 
/**
 * Null when a site names a row that isn't there.
 */
attach: AttachRow | null, base: PlacedBaseRow | null, 
/**
 * The keys that a map object has to have: of the place, of the condition, and the step.
 */
scenario: [number, number, number] | null, };

/**
 * The view of the Param Editor whose active row is asked for.
 */
export type ShownIn = { view: number, };

/**
 * A row of `LotResultSmallBaseAndSpot`.
 */
export type SiteRow = { param: string, id: number, attachId: number, 
/**
 * Null when there is no such row.
 */
attach: AttachRow | null, baseId: number, base: PlacedBaseRow | null, variation: number, };

/**
 * What to do with the slots of a row.
 */
export type SlotChange = { "One": { slot: number, on: boolean, } } | "All" | "None" | "Invert";

/**
 * The asset that holds a treasure.
 */
export type Treasure = { map: string, part: string, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'map/treasure/find': 'task',
  'map/random-appear': 'query',
  'map/random-appear/is-taken': 'query',
  'map/random-appear/change': 'edit',
  'map/random-appear/add-other-half': 'edit',
  'map/placement': 'query',
  'map/patterns': 'query',
  'map/pattern': 'query',
  'map/pattern/clone': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'map/random-appear': { args: ShownIn; result: RandomSlots | null }
    'map/random-appear/is-taken': { args: FreeId; result: boolean }
    'map/random-appear/change': { args: ChangeSlots; result: null }
    'map/random-appear/add-other-half': { args: AddOtherHalf; result: null }
    'map/placement': { args: ShownIn; result: RowPlacement | null }
    'map/patterns': { args: null; result: MapPatterns | null }
    'map/pattern': { args: OfPattern; result: MapPattern }
    'map/pattern/clone': { args: ClonePattern; result: null }
  }
  interface ProjectTasks {
    'map/treasure/find': { args: LotRow; result: Treasure | null }
  }
}
