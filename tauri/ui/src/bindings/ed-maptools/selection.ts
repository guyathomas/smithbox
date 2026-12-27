// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { ChangedIds, Changes, DocId, Reveal } from '../contract'

export type AdjustMapObjectsToGrid = { view: number, grid: GridKind, };

export type ChangeMapGroup = { 
/**
 * Adds the selected objects, or else takes them out.
 */
add: boolean, view: number, group: string, };

export type DescribeMapObjects = { view: number, language: MapNameLanguage, };

/**
 * C#: `ViewportGridType`
 */
export type GridKind = "Primary" | "Secondary" | "Tertiary";

/**
 * What a collision and the parts on it are to each other.
 */
export type MapCollisionPartner = "Parts" | "Collision";

export type MapGroupInfo = { id: string, name: string, 
/**
 * The names of its objects.
 */
objects: Array<string>, };

/**
 * For the panel.
 */
export type MapGroupsState = { map: string, 
/**
 * How many groups the map has.
 */
count: number, 
/**
 * Whether objects of the map are selected.
 */
hasSelection: boolean, group: MapGroupInfo | null, };

export type MapNameLanguage = "Japanese" | "English";

export type MapQueryOfView = { view: number, };

/**
 * What can be done with the selection.
 */
export type MapSelectionAbout = { count: number, hasModel: boolean, hasLayer: boolean, partner: MapCollisionPartner | null, };

/**
 * Each input is one condition, as the search of Map Contents takes it.
 */
export type MatchingMapObjects = { view: number, inputs: Array<string>, 
/**
 * Whether one that fits is enough.
 */
any: boolean, };

export type OfMapGroup = { view: number, group: string, };

export type RenameMapGroup = { name: string, view: number, group: string, };

/**
 * Why a term can't match anything, for a warning beside the search.
 */
export type SearchProblem = { "Incomplete": string } | { "NoProperty": string } | { "NotANumber": { value: string, comparator: string, } };

export type SelectLike = { view: number, like: SelectMapObjectsLike, };

export type SelectMapGroup = { 
/**
 * To what is selected already.
 */
add: boolean, view: number, group: string, };

/**
 * What the selected objects have in common with those to select.
 */
export type SelectMapObjectsLike = "Type" | "ModelName" | "Layer";

export type ShowMapGroup = { visible: boolean, view: number, group: string, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'map/selection/about': 'query',
  'map/selection/names': 'query',
  'map/selection/like': 'edit',
  'map/selection/problems': 'query',
  'map/selection/matching': 'edit',
  'map/selection/add-partners': 'edit',
  'map/groups/state': 'query',
  'map/groups/create': 'edit',
  'map/groups/deselect': 'edit',
  'map/groups/rename': 'edit',
  'map/groups/delete': 'edit',
  'map/groups/change-objects': 'edit',
  'map/groups/select': 'edit',
  'map/groups/show': 'edit',
  'map/selection/adjust-to-grid': 'edit',
  'map/names/available': 'query',
  'map/names/describe': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'map/selection/about': { args: MapQueryOfView; result: MapSelectionAbout }
    'map/selection/names': { args: MapQueryOfView; result: string }
    'map/selection/like': { args: SelectLike; result: number }
    'map/selection/problems': { args: MatchingMapObjects; result: Array<SearchProblem> }
    'map/selection/matching': { args: MatchingMapObjects; result: number }
    'map/selection/add-partners': { args: MapQueryOfView; result: number }
    'map/groups/state': { args: MapQueryOfView; result: MapGroupsState | null }
    'map/groups/create': { args: MapQueryOfView; result: null }
    'map/groups/deselect': { args: MapQueryOfView; result: null }
    'map/groups/rename': { args: RenameMapGroup; result: null }
    'map/groups/delete': { args: OfMapGroup; result: null }
    'map/groups/change-objects': { args: ChangeMapGroup; result: null }
    'map/groups/select': { args: SelectMapGroup; result: Array<number> }
    'map/groups/show': { args: ShowMapGroup; result: null }
    'map/selection/adjust-to-grid': { args: AdjustMapObjectsToGrid; result: Changes | null }
    'map/names/available': { args: null; result: boolean }
  }
  interface ProjectTasks {
    'map/names/describe': { args: DescribeMapObjects; result: Changes | null }
  }
}
