// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { ChangedIds, Changes, DocId, Reveal } from '../contract'

export type Base = { base: string, alias: string, variation: number, patterns: number, placed: boolean, };

export type Candidate = { object: number, name: string, linked: boolean, overlap: number, gap: number, hasGroups: boolean, };

export type Change = { "kind": "Create", name: string, } | { "kind": "Match" } | { "kind": "MatchAll" } | { "kind": "Load" } | { "kind": "Return", collision: number, } | { "kind": "Copy", collision: number, };

export type CollisionInfo = { connections: Array<Connection>, suggestions: Array<Destination>, };

export type CommunityName = { object: number, name: string, };

export type Connection = { object: number, name: string, target: string | null, mismatch: boolean, };

export type ConnectionInfo = { destination: Destination | null, collisionName: string | null, collision: number | null, mismatch: boolean, groups: number, loadLevel: number | null, loadProblem: boolean, gate: string, targets: number, areas: number, maxTargets: number, maxAreas: number, reciprocal: Reciprocal | null, };

export type Created = { view: number, object: number, };

export type Destination = { name: string, alias: string, exists: boolean, loaded: number | null, };

export type Details = { stamp: Stamp, jump: Jump | null, destination: Destination | null, collision: CollisionInfo | null, connection: ConnectionInfo | null, bases: Array<Base>, };

export type EditConnection = { stamp: Stamp, change: Change, };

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

export type InspectTarget = { stamp: Stamp, name: string, };

export type Jump = { param: string, row: number, name: string, alias: string | null, };

export type MapProperties = { search: string, exact: boolean, 
/**
 * All the selected objects that have fields, in selection order.
 */
objects: Array<number>, 
/**
 * Editing different kinds together would silently discard fields. DS2 row edits are also single-object.
 */
mixed: boolean, docs: Array<DocId>, map: DocId | null, mapName: string, mapAlias: string, first: EntityInfo | null, entry: boolean, canAddAtlas: boolean, rename: RenamePreview | null, community: string, shape: string | null, shapes: Array<string>, };

export type MaskChange = { values: MaskValues, section: number, mask: number | null, };

export type MaskValues = { model: string, objects: Array<[number, number]>, };

export type OfObject = { view: number, object: number, };

export type PlaceBase = { stamp: Stamp, base: string, variation: number, reset: boolean, };

export type PropertyFilter = { view: number, text: string, exact: boolean, };

export type PropertyView = { view: number, };

export type Reciprocal = { back: Array<Connection>, candidates: Array<Candidate> | null, problem: string | null, maxGap: number, };

export type RegionShape = { object: number, shape: string, };

export type RenamePreview = { hasModels: boolean, references: number, referrers: number, named: Array<string>, };

/**
 * What a part, region or event is, by one name for all games (`EntityHelper`). An object of the older games is an
 * asset here. Those that the editor treats like any other have none.
 */
export type Role = "MapPiece" | "Asset" | "DummyAsset" | "PrefabAsset" | "Enemy" | "DummyEnemy" | "Player" | "Collision" | "ConnectCollision" | "Navmesh" | "Treasure" | "ObjAct" | "PatrolInfo" | "Mount" | "Connection";

export type Stamp = { view: number, instance: number, object: number, source: [DocId, number], target: [DocId, number] | null, };

export type TargetCheck = { problem: string | null, destination: Destination | null, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'map/properties/info': 'query',
  'map/properties/related': 'query',
  'map/properties/connection-target': 'query',
  'map/properties/connection': 'edit',
  'map/properties/base': 'edit',
  'map/properties/frame': 'query',
  'map/properties/asset-mask': 'edit',
  'map/properties/search': 'edit',
  'map/properties/community-name': 'task',
  'map/properties/shape': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'map/properties/info': { args: PropertyView; result: MapProperties }
    'map/properties/related': { args: OfObject; result: Details | null }
    'map/properties/connection-target': { args: InspectTarget; result: TargetCheck }
    'map/properties/connection': { args: EditConnection; result: Created | null }
    'map/properties/base': { args: PlaceBase; result: null }
    'map/properties/frame': { args: OfObject; result: null }
    'map/properties/asset-mask': { args: MaskChange; result: null }
    'map/properties/search': { args: PropertyFilter; result: null }
    'map/properties/shape': { args: RegionShape; result: Changes | null }
  }
  interface ProjectTasks {
    'map/properties/community-name': { args: CommunityName; result: null }
  }
}
