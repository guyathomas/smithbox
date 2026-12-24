// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { ChangedIds, Changes, DocId, Reveal } from '../contract'

/**
 * The fields of a part that the rule looks at.
 */
export type Appearance = { 
/**
 * -1 is every variation.
 */
variation: number, 
/**
 * An asset that is also there in the variation ten higher, in the maps that allow it.
 */
alsoPlus10: boolean, 
/**
 * The row of `RandomAppearParam`. 0 is none.
 */
randomAppear: number, };

/**
 * The region of an attach point.
 */
export type AttachRegion = { map: string, name: string, };

/**
 * What a search for the region of an attach point found.
 */
export type AttachSearch = { entityId: number, 
/**
 * The small tile that the row names.
 */
tile: string, 
/**
 * Null when no tile there has the region.
 */
region: AttachRegion | null, };

/**
 * Gives connects the model and the place of their collision.
 */
export type Fit = { collision: number, connects: Array<number>, };

export type FoundParts = { 
/**
 * In milliseconds since 1970.
 */
scannedAt: number, parts: Array<SessionPart>, };

export type InVariation = { map: string, variation: number, };

export type InView = { view: number, map: string, };

export type ListParts = { with: PartsWith, };

export type NewConnect = { collision: number, 
/**
 * The name of the map that it leads to.
 */
target: string, };

export type OfBase = { base: string, };

export type OfMap = { map: string, };

/**
 * A row of `SmallBaseAndSpotAttachPoint`, by its unique id.
 */
export type OfRow = { row: number, };

/**
 * Which parts to list.
 */
export type PartsWith = { "randomAppear": number } | { "scenario": [number, number, number] };

/**
 * A small base that a pattern of the world of Nightreign puts somewhere: a row of `LotResultSmallBaseAndSpot`.
 */
export type PatternSite = { pattern: number, row: number, 
/**
 * The row of `SmallBaseAndSpotAttachPoint`.
 */
attachRow: number, 
/**
 * The entity ID of the region that the base is put at. 0 when there is none.
 */
region: number, 
/**
 * `m32_10_00_00`. Null when the row has none.
 */
base: string | null, 
/**
 * What the row of the base is called. Can be empty.
 */
baseName: string, variation: number, };

/**
 * A small base of Nightreign that is shown where a pattern puts it. Nothing of that is saved.
 */
export type PlacedBase = { base: string, 
/**
 * The map with the region that it is at.
 */
map: string, region: string, 
/**
 * How much higher than the region it is, as `MapDefaultInfoParam` says.
 */
offsetY: number, };

export type RelatedMap = { map: string, relation: Relation, };

/**
 * What a tile is to another that covers a part of it or more than it.
 */
export type Relation = "Parent" | "Ancestor" | "Child" | "Descendant";

/**
 * A part that not every session has.
 */
export type SessionPart = { map: string, name: string, 
/**
 * `Asset` or `Enemy`.
 */
class: string, 
/**
 * 0 when it has none.
 */
entityId: number, appearance: Appearance, 
/**
 * The keys of its scenario: of the place, of the condition, and the step.
 */
scenario: [number, number, number] | null, };

/**
 * Loads the maps for it when they aren't open.
 */
export type ShowBase = { view: number, base: string, 
/**
 * The map with the region.
 */
map: string, region: string, };

export type Sites = { of: SitesOf, };

/**
 * Which sites to list.
 */
export type SitesOf = { "region": number } | { "base": string } | { "pattern": number };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'map/related': 'query',
  'map/load-related': 'edit',
  'map/connect/problem': 'query',
  'map/connect/create': 'edit',
  'map/connect/fit': 'edit',
  'map/session-parts/scan': 'task',
  'map/session-parts': 'query',
  'map/session-parts/count': 'query',
  'map/pattern-sites': 'query',
  'map/attach-point/find': 'task',
  'map/small-bases': 'query',
  'map/small-base/show': 'edit',
  'map/small-base/reset': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'map/related': { args: OfMap; result: Array<RelatedMap> }
    'map/load-related': { args: InView; result: null }
    'map/connect/problem': { args: NewConnect; result: string | null }
    'map/connect/create': { args: NewConnect; result: Changes | null }
    'map/connect/fit': { args: Fit; result: Changes | null }
    'map/session-parts': { args: ListParts; result: FoundParts | null }
    'map/session-parts/count': { args: InVariation; result: number | null }
    'map/pattern-sites': { args: Sites; result: Array<PatternSite> | null }
    'map/small-bases': { args: null; result: Array<PlacedBase> }
    'map/small-base/show': { args: ShowBase; result: null }
    'map/small-base/reset': { args: OfBase; result: null }
  }
  interface ProjectTasks {
    'map/session-parts/scan': { args: null; result: null }
    'map/attach-point/find': { args: OfRow; result: AttachSearch }
  }
}
