// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { ChangedIds, Changes, DocId, PropertyEdit, Reveal } from '../contract'

export type AddAtlasEntry = { part: number, 
/**
 * Model whose baked textures the picker showed, if known.
 */
model: string | null, 
/**
 * The node of the light atlas file.
 */
file: number, 
/**
 * The number of the texture.
 */
atlasId: number, 
/**
 * An entry of the file with the place in the texture to use. Null for the whole texture.
 */
regionOf: number | null, };

export type ApplySaved = { objects: Array<number>, 
/**
 * Which of the values in the settings.
 */
value: Saved, };

/**
 * What the picker displayed. A file or region can change without its node changing.
 */
export type AtlasChoice = { part: number, model: string, file: AtlasFile, atlasId: number, 
/**
 * Null means the whole texture.
 */
region: AtlasRegion | null, };

/**
 * A light atlas file that a part can get an entry in.
 */
export type AtlasFile = { node: number, name: string, 
/**
 * The number of the light maps that it is for. The game uses `0000`, so that is the one to offer first.
 */
bake: string, 
/**
 * The part has an entry in it already. The game only reads one.
 */
hasEntry: boolean, };

/**
 * The place in a texture that another entry uses. The last of the model is the one to offer first.
 */
export type AtlasRegion = { entry: number, partName: string, offset: [number, number], scale: [number, number], };

export type AtlasTarget = { part: number, file: number, };

export type AtlasTextures = { model: string, ids: Array<number>, };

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
export type Classes = { parts: Array<string>, regions: Array<string>, events: Array<string>, 
/**
 * Dark Souls II: the kinds that are rows of the map's params, which have no classes.
 */
rows: Array<EntityKind>, };

export type ClearReferences = { fields: Array<FieldOf>, };

/**
 * What is copied, for all views of the Map Editor.
 */
export type Clipboard = { count: number, 
/**
 * The name of one object, or else how many there are.
 */
text: string, 
/**
 * The names of the maps that they are from.
 */
maps: Array<string>, 
/**
 * Which of these maps are open.
 */
open: Array<DocId>, };

/**
 * Copies as many items as both arrays have.
 */
export type CopyArray = { from: number, to: Array<number>, path: string, };

export type Create = { map: DocId, 
/**
 * `Part`, `Region` or `Event`, or one of the [`rows`](Classes::rows).
 */
kind: EntityKind, 
/**
 * `Enemy`. Rows have none.
 */
class: string, 
/**
 * Values that differ from those of a new object, such as the model of a part, which it is named after.
 */
fields: Array<PropertyEdit>, 
/**
 * Where the user places things in the viewport. Null without one.
 */
at: [number, number, number] | null, };

export type Delete = { objects: Array<number>, 
/**
 * Empties the references that `map/object/broken-references` has. A map can't be saved with them.
 */
clearReferences: boolean, };

/**
 * The rest is in the settings of the Duplicate tool.
 */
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
 * Makes a selection group of the copies.
 */
group: boolean, };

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

/**
 * A field that refers to an object.
 */
export type FieldUse = { 
/**
 * The object with the field.
 */
object: number, path: string, name: string, target: number, };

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

export type OfAtlas = { part: number, file: number, 
/**
 * The number of the texture.
 */
atlasId: number, };

export type OfMap = { map: DocId, };

export type OfObjects = { objects: Array<number>, };

export type OfPart = { part: number, };

export type Paste = { map: DocId, 
/**
 * Where the user places things in the viewport, if there is one. The settings say whether it counts.
 */
at: [number, number, number] | null, };

/**
 * Pastes each object into the map it is from.
 */
export type PasteBack = { 
/**
 * As for `map/object/paste`, for each map.
 */
at: [number, number, number] | null, };

export type PastedMaps = { 
/**
 * Of one step for each view that has some of the maps.
 */
changes: Array<Changes>, 
/**
 * That some objects weren't pasted, because their map isn't open.
 */
warning: string | null, };

export type References = { references: Array<FieldUse>, 
/**
 * Whether to empty them too, to ask the user. Null when there are none.
 */
question: string | null, };

/**
 * Several objects get the name with a number behind it. The settings say whether references to them follow.
 */
export type Rename = { objects: Array<number>, name: string, };

export type Reorder = { objects: Array<number>, direction: MapOrderDirection, };

/**
 * A value that the user keeps to give it to other objects (`ApplySavedPosition`).
 */
export type Saved = "Position" | "Rotation" | "Scale";

export type SetGroups = { groups: Array<GroupsOf>, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'map/object/classes': 'query',
  'map/object/create': 'edit',
  'map/object/delete': 'edit',
  'map/object/duplicate': 'edit',
  'map/object/replicate': 'edit',
  'map/object/move': 'edit',
  'map/object/apply-saved': 'edit',
  'map/object/reorder': 'edit',
  'map/object/change-class': 'edit',
  'map/object/rename': 'edit',
  'map/object/rename-after-model': 'edit',
  'map/object/broken-references': 'query',
  'map/object/copy': 'edit',
  'map/object/copied': 'query',
  'map/object/paste': 'edit',
  'map/object/paste-back': 'edit',
  'map/light-atlas/files': 'query',
  'map/light-atlas/textures': 'task',
  'map/light-atlas/regions': 'query',
  'map/light-atlas/apply': 'task',
  'map/light-atlas/add-entry': 'edit',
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
    'map/object/replicate': { args: OfObjects; result: Changes | null }
    'map/object/move': { args: MoveObjects; result: Changes | null }
    'map/object/apply-saved': { args: ApplySaved; result: Changes | null }
    'map/object/reorder': { args: Reorder; result: Changes | null }
    'map/object/change-class': { args: ChangeClass; result: Changes | null }
    'map/object/rename': { args: Rename; result: Changes | null }
    'map/object/rename-after-model': { args: OfObjects; result: Changes | null }
    'map/object/broken-references': { args: BrokenBy; result: References }
    'map/object/copy': { args: OfObjects; result: Clipboard }
    'map/object/copied': { args: null; result: Clipboard }
    'map/object/paste': { args: Paste; result: Changes | null }
    'map/object/paste-back': { args: PasteBack; result: PastedMaps }
    'map/light-atlas/files': { args: OfPart; result: Array<AtlasFile> }
    'map/light-atlas/regions': { args: OfAtlas; result: Array<AtlasRegion> }
    'map/light-atlas/add-entry': { args: AddAtlasEntry; result: Changes | null }
    'map/field/edit': { args: EditField; result: Changes | null }
    'map/field/copy-array': { args: CopyArray; result: Changes | null }
    'map/field/set-groups': { args: SetGroups; result: Changes | null }
    'map/field/clear-references': { args: ClearReferences; result: Changes | null }
  }
  interface ProjectTasks {
    'map/light-atlas/textures': { args: AtlasTarget; result: AtlasTextures }
    'map/light-atlas/apply': { args: AtlasChoice; result: Changes | null }
  }
}
