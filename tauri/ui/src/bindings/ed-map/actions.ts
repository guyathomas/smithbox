// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { ChangedIds, Changes, DocId, PropertyEdit, Reveal } from '../contract'

export type BrokenBy = { 
/**
 * They are deleted, or moved to this map.
 */
objects: Array<number>, map: DocId | null, };

export type ChangeClass = { objects: Array<number>, 
/**
 * `DummyEnemy`. All objects have to be of a list that has it.
 */
class: string, };

/**
 * What can be created in a map, in the order of the file format.
 */
export type Classes = { parts: Array<string>, regions: Array<string>, events: Array<string>, };

export type ClearReferences = { fields: Array<FieldOf>, };

/**
 * Copies as many items as both arrays have.
 */
export type CopyArray = { from: number, to: Array<number>, path: string, };

export type Create = { map: DocId, 
/**
 * `Part`, `Region` or `Event`.
 */
kind: EntityKind, 
/**
 * `Enemy`
 */
class: string, 
/**
 * Values that differ from those of a new object, such as the model of a part, which it is named after.
 */
fields: Array<PropertyEdit>, };

export type Delete = { objects: Array<number>, 
/**
 * Empties the references that `map/object/broken-references` has. A map can't be saved with them.
 */
clearReferences: boolean, };

export type Duplicate = { objects: Array<number>, 
/**
 * Null for the map that each is in.
 */
map: DocId | null, 
/**
 * The node of the light file that lights go to. Another map needs it for them.
 */
node: number | null, 
/**
 * Behind the others of their class, instead of right behind the originals.
 */
atEnd: boolean, };

export type EditField = { objects: Array<number>, edit: PropertyEdit, 
/**
 * Only shows it, while it is dragged or typed.
 */
live: boolean, };

/**
 * What an object of a map is (`MsbEntityType`). The names are in links and settings.
 */
export type EntityKind = "MapRoot" | "Editor" | "Part" | "Region" | "Event" | "Models" | "Routes" | "Layers" | "Light" | "PartPose" | "DS2Generator" | "DS2GeneratorRegist" | "DS2Event" | "DS2EventLocation" | "DS2ObjectInstance" | "AutoInvadePoint" | "LightAtlas" | "LightProbeVolume" | "Navmesh" | "AssetConfiguration" | "MultiPlayerWall" | "MapLimitArea" | "MapLimitEdge" | "FogVolume";

export type FieldOf = { object: number, path: string, };

export type GroupsOf = { object: number, 
/**
 * `DrawGroups`, or `DisplayGroupStruct` for the groups there with their condition.
 */
path: string, 
/**
 * A bit for each group.
 */
groups: Array<number>, };

/**
 * Which way objects go in the list of their class.
 */
export type MapOrderDirection = "up" | "down" | "top" | "bottom";

export type MoveObjects = { objects: Array<number>, 
/**
 * Null for the end of the map that each is in.
 */
map: DocId | null, 
/**
 * The node of the light file that lights go to. Another map needs it for them.
 */
node: number | null, 
/**
 * Empties the references that `map/object/broken-references` has. They mean nothing in the other map.
 */
clearReferences: boolean, };

export type OfMap = { map: DocId, };

export type OfObjects = { objects: Array<number>, };

export type ReferenceInfo = { 
/**
 * The object that has the field.
 */
referrer: number, referrerName: string, 
/**
 * `PartNames[2]`
 */
path: string, 
/**
 * What the field holds.
 */
text: string, target: number, };

export type References = { references: Array<ReferenceInfo>, 
/**
 * Whether to empty them too, to ask the user. Null when there are none, and for what isn't about to happen.
 */
question: string | null, };

/**
 * Several objects get the name with a number behind it. The settings say whether references to them follow.
 */
export type Rename = { objects: Array<number>, name: string, };

export type Reorder = { objects: Array<number>, direction: MapOrderDirection, };

export type SetGroups = { groups: Array<GroupsOf>, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'map/object/classes': 'query',
  'map/object/create': 'edit',
  'map/object/delete': 'edit',
  'map/object/duplicate': 'edit',
  'map/object/move': 'edit',
  'map/object/reorder': 'edit',
  'map/object/change-class': 'edit',
  'map/object/rename': 'edit',
  'map/object/rename-after-model': 'edit',
  'map/object/references': 'query',
  'map/object/broken-references': 'query',
  'map/field/edit': 'edit',
  'map/field/copy-array': 'edit',
  'map/field/set-groups': 'edit',
  'map/field/clear-references': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'map/object/classes': { args: OfMap; result: Classes }
    'map/object/create': { args: Create; result: Changes | null }
    'map/object/delete': { args: Delete; result: Changes | null }
    'map/object/duplicate': { args: Duplicate; result: Changes | null }
    'map/object/move': { args: MoveObjects; result: Changes | null }
    'map/object/reorder': { args: Reorder; result: Changes | null }
    'map/object/change-class': { args: ChangeClass; result: Changes | null }
    'map/object/rename': { args: Rename; result: Changes | null }
    'map/object/rename-after-model': { args: OfObjects; result: Changes | null }
    'map/object/references': { args: OfObjects; result: References }
    'map/object/broken-references': { args: BrokenBy; result: References }
    'map/field/edit': { args: EditField; result: Changes | null }
    'map/field/copy-array': { args: CopyArray; result: Changes | null }
    'map/field/set-groups': { args: SetGroups; result: Changes | null }
    'map/field/clear-references': { args: ClearReferences; result: Changes | null }
  }
}
