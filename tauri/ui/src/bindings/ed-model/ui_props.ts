// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { DocId } from '../contract'

export type CollisionInfo = { name: string, 
/**
 * The binder beside the model's own that has it.
 */
binder: string | null, };

/**
 * Whose space the points of an EDGE file are in.
 */
export type EdgeInfo = { 
/**
 * Sekiro: the collision that has the file. The points are in its space, and the file isn't saved here. Null when the file is
 * the model's own.
 */
collision: string | null, 
/**
 * The map pieces with this model and the collision that places each, by their names in the map.
 */
placements: Array<string>, 
/**
 * The one that the viewport shows.
 */
placement: number, };

export type OfModelView = { view: number, };

export type PlaceEdge = { view: number, 
/**
 * An index into `placements`.
 */
placement: number, };

/**
 * What the panel shows beside the fields.
 */
export type PropertiesInfo = { 
/**
 * What can be edited: the selected objects, if they are of one type. Empty with a reason in `mixed` or `collision`, or
 * because nothing is selected.
 */
objects: Array<number>, 
/**
 * The type of the objects.
 */
typeName: string | null, 
/**
 * The types of what is selected, when there are several.
 */
mixed: Array<string>, 
/**
 * The collision is selected, which has no fields here.
 */
collision: CollisionInfo | null, 
/**
 * The EDGE file is selected.
 */
edge: EdgeInfo | null, 
/**
 * The path in the only material that is selected.
 */
material: string | null, 
/**
 * The file of the model, as the project has it.
 */
file: string | null, 
/**
 * As `model/properties/search` set it.
 */
search: string, exact: boolean, docs: Array<DocId>, };

export type SearchModelProperties = { view: number, 
/**
 * For names of fields, or for values after `val:`.
 */
text: string, exact: boolean, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'model/properties/info': 'query',
  'model/properties/search': 'edit',
  'model/edge/place': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'model/properties/info': { args: OfModelView; result: PropertiesInfo }
    'model/properties/search': { args: SearchModelProperties; result: null }
    'model/edge/place': { args: PlaceEdge; result: null }
  }
}
