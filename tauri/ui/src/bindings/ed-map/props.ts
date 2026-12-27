// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { DocId } from '../contract'

export type BaseHere = { base: string, variation: number, text: string, 
/**
 * It is shown at this region now.
 */
isPlaced: boolean, };

/**
 * A connect collision of Elden Ring.
 */
export type Connect = { target: OtherMap | null, 
/**
 * The name of its collision. Null when it names none.
 */
collision: string | null, 
/**
 * Null when the map doesn't have it.
 */
collisionObject: number | null, 
/**
 * Whether it has the model and the place of its collision.
 */
fits: boolean, 
/**
 * What it does, in sentences.
 */
texts: Array<Told>, usage: Told, 
/**
 * The connects of the target that lead here, if it is open.
 */
back: Array<NamedObject> | null, };

export type ConnectOfCollision = { object: number, name: string, target: string | null, fits: boolean, };

/**
 * What there is depends on the object. Most have nothing.
 */
export type Connections = { 
/**
 * The map that a region, or a connect of another game than Elden Ring, leads to.
 */
target: OtherMap | null, connect: Connect | null, collision: ConnectsOfCollision | null, 
/**
 * Nightreign: the small bases that the patterns put at a region.
 */
bases: Array<BaseHere>, 
/**
 * The rows of params that the model of a part has.
 */
params: Array<ParamOfModel>, };

/**
 * The connects of a collision of Elden Ring.
 */
export type ConnectsOfCollision = { connects: Array<ConnectOfCollision>, };

/**
 * What the panel shows beside the fields.
 */
export type MapPropertiesInfo = { 
/**
 * The selected objects, if there is something to edit about all of them.
 */
objects: Array<number>, 
/**
 * `Enemy`. Null when they are of several types, which have no fields together.
 */
typeName: string | null, 
/**
 * What the type is for.
 */
typeHelp: string, 
/**
 * They are rows of params, and those are edited one at a time.
 */
isTooMany: boolean, 
/**
 * The map of the first one.
 */
map: string, mapAlias: string, naming: Naming | null, 
/**
 * Whether the objects have a map of the game to be compared with: a part, region or event.
 */
canCompare: boolean, 
/**
 * As `map/properties/search` set it.
 */
search: string, exact: boolean, docs: Array<DocId>, };

export type NamedObject = { object: number, name: string, };

/**
 * The names of the objects.
 */
export type Naming = { 
/**
 * Of the first one.
 */
name: string, 
/**
 * The name that the community has for it. Null for a map without such names.
 */
community: string | null, 
/**
 * All are parts with a model that they can be named after.
 */
hasModels: boolean, 
/**
 * The fields with a name of these objects.
 */
references: number, 
/**
 * The objects with these fields.
 */
referrers: number, 
/**
 * The first of them, `Region a › PartName → Enemy b`.
 */
named: Array<string>, };

export type NewCommunityName = { object: number, 
/**
 * Empty to have none.
 */
name: string, };

export type OfConnectedObject = { object: number, };

export type OfMapPropertiesView = { view: number, };

export type OtherMap = { name: string, alias: string, state: OtherMapState, };

export type OtherMapState = "Open" | "Closed" | "Missing";

export type ParamOfModel = { text: string, 
/**
 * A link to the row.
 */
command: string, };

export type SearchMapProperties = { view: number, 
/**
 * For names of fields, or for values after `val:`.
 */
text: string, exact: boolean, };

export type Told = { text: string, isWarning: boolean, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'map/properties/info': 'query',
  'map/properties/search': 'edit',
  'map/object/set-community-name': 'task',
  'map/properties/connections': 'query',
  'map/connect/suggestions': 'query',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'map/properties/info': { args: OfMapPropertiesView; result: MapPropertiesInfo }
    'map/properties/search': { args: SearchMapProperties; result: null }
    'map/properties/connections': { args: OfConnectedObject; result: Connections }
    'map/connect/suggestions': { args: OfConnectedObject; result: Array<OtherMap> }
  }
  interface ProjectTasks {
    'map/object/set-community-name': { args: NewCommunityName; result: null }
  }
}
