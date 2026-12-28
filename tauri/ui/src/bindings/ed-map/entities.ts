// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

/**
 * What an object of a map is, to show it anywhere.
 */
export type EntityInfo = { entityId?: number, id: number, kind: EntityKind, 
/**
 * The last part of the C# type, such as `Enemy`.
 */
typeName: string, role: Role | null, 
/**
 * In the file. Empty when it has none.
 */
name: string, 
/**
 * The name, or what stands for it.
 */
shownName: string, 
/**
 * What its model is called, who an NPC is or what a treasure holds.
 */
alias: string | null, parent: number | null, };

/**
 * What an object of a map is (`MsbEntityType`). The names are in links and settings.
 */
export type EntityKind = "MapRoot" | "Editor" | "Part" | "Region" | "Event" | "Models" | "Routes" | "Layers" | "Light" | "PartPose" | "DS2Generator" | "DS2GeneratorRegist" | "DS2Event" | "DS2EventLocation" | "DS2ObjectInstance" | "AutoInvadePoint" | "LightAtlas" | "LightProbeVolume" | "Navmesh" | "AssetConfiguration" | "MultiPlayerWall" | "MapLimitArea" | "MapLimitEdge" | "FogVolume";

/**
 * A field that refers to an object.
 */
export type FieldUse = { 
/**
 * The object with the field.
 */
object: number, path: string, name: string, target: number, };

/**
 * A name in a field and the objects that have it.
 */
export type NamedObjects = { name: string, objects: Array<EntityInfo>, };

/**
 * Who an object refers to and who refers to it.
 */
export type ObjectReferences = { from: Array<NamedObjects>, to: Array<EntityInfo>, };

/**
 * Where an object is. Not the numbers in its fields: those may be radians, or be missing.
 */
export type ObjectTransform = { 
/**
 * Relative to its parent, as are the rotation and the scale.
 */
position: [number, number, number], 
/**
 * In degrees: around X first, then Z, then Y.
 */
rotation: [number, number, number], 
/**
 * Of a region, the size of its shape.
 */
scale: [number, number, number], 
/**
 * In the world, in rows. The last one has the position.
 */
world: [[number, number, number, number], [number, number, number, number], [number, number, number, number], [number, number, number, number]], 
/**
 * False for what is in no place, such as an event. The numbers are those of its fields all the same.
 */
isPlaced: boolean, };

/**
 * The fields that refer to an object, and those of its own that refer to others.
 */
export type ObjectUses = { from: Array<FieldUse>, to: Array<FieldUse>, };

export type OfObject = { object: number, };

export type OfObjects = { objects: Array<number>, };

/**
 * What a part, region or event is, by one name for all games (`EntityHelper`). An object of the older games is an
 * asset here. Those that the editor treats like any other have none.
 */
export type Role = "MapPiece" | "Asset" | "DummyAsset" | "PrefabAsset" | "Enemy" | "DummyEnemy" | "Player" | "Collision" | "ConnectCollision" | "Navmesh" | "Treasure" | "ObjAct" | "PatrolInfo" | "Mount" | "Connection";

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'map/entities/info': 'query',
  'map/entities/transform': 'query',
  'map/entities/references': 'query',
  'map/entities/uses': 'query',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'map/entities/info': { args: OfObjects; result: Array<EntityInfo> }
    'map/entities/transform': { args: OfObject; result: ObjectTransform }
    'map/entities/references': { args: OfObject; result: ObjectReferences }
    'map/entities/uses': { args: OfObject; result: ObjectUses }
  }
}
