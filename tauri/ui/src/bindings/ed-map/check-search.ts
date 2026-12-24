// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { ChangedIds, Changes, DocId, Reveal, VanillaStatus } from '../contract'

/**
 * A field that isn't as in the game.
 */
export type ChangedField = { path: string, current: string, vanilla: string, canRevert: boolean, };

export type Checked = { problems: Array<Problem>, 
/**
 * Whether the settings keep the maps from being saved with them.
 */
stopsSave: boolean, };

/**
 * An object beside that of the game.
 */
export type Compared = { 
/**
 * `None` when `map/vanilla/read` wasn't called for the map yet.
 */
status: VanillaStatus, fields: Array<ChangedField>, };

/**
 * What an object of a map is (`MsbEntityType`). The names are in links and settings.
 */
export type EntityKind = "MapRoot" | "Editor" | "Part" | "Region" | "Event" | "Models" | "Routes" | "Layers" | "Light" | "PartPose" | "DS2Generator" | "DS2GeneratorRegist" | "DS2Event" | "DS2EventLocation" | "DS2ObjectInstance" | "AutoInvadePoint" | "LightAtlas" | "LightProbeVolume" | "Navmesh" | "AssetConfiguration" | "MultiPlayerWall" | "MapLimitArea" | "MapLimitEdge" | "FogVolume";

export type Found = { objects: Array<number>, problems: Array<SearchProblem>, 
/**
 * It asks for changed objects, and `map/vanilla/read` wasn't called for the map yet.
 */
needsVanilla: boolean, };

export type OfMap = { map: DocId, };

export type OfObject = { object: number, };

/**
 * Something wrong with an object of a map (`MapCheckIssue`).
 */
export type Problem = { map: string, object: number, kind: ProblemKind, severity: Severity, 
/**
 * The field with a broken reference, such as `PartNames[2]`. The user can clear it.
 */
path: string | null, 
/**
 * A line in the user's language.
 */
message: string, };

/**
 * What is wrong, in the order it is listed.
 */
export type ProblemKind = "BrokenReference" | "DS2DuplicateID" | "DuplicateName" | "DuplicateEntityID" | "MissingParamRow" | "ConnectCollision" | "SessionPlacement";

/**
 * An object of the game that the map doesn't have.
 */
export type RemovedObject = { 
/**
 * Its place in the game's map, for `map/vanilla/restore`.
 */
place: number, kind: EntityKind, 
/**
 * Such as `Enemy`.
 */
typeName: string, name: string, };

/**
 * Why a term can't match anything, for a warning beside the search.
 */
export type SearchProblem = { "Incomplete": string } | { "NoProperty": string } | { "NotANumber": { value: string, comparator: string, } };

export type Severity = "Error" | "Warning";

export type ToCheck = { 
/**
 * The names of open maps. Null for all.
 */
maps: Array<string> | null, };

export type ToFind = { map: DocId, text: string, exact: boolean, };

export type ToRestore = { map: DocId, 
/**
 * Of `map/vanilla/removed`.
 */
places: Array<number>, };

export type ToRevert = { objects: Array<number>, 
/**
 * Those of `map/vanilla/compare`. Null for all.
 */
paths: Array<string> | null, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'map/check': 'query',
  'map/search': 'query',
  'map/vanilla/read': 'task',
  'map/vanilla/compare': 'query',
  'map/vanilla/removed': 'query',
  'map/vanilla/revert': 'edit',
  'map/vanilla/restore': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'map/check': { args: ToCheck; result: Checked }
    'map/search': { args: ToFind; result: Found }
    'map/vanilla/compare': { args: OfObject; result: Compared }
    'map/vanilla/removed': { args: OfMap; result: Array<RemovedObject> }
    'map/vanilla/revert': { args: ToRevert; result: Changes | null }
    'map/vanilla/restore': { args: ToRestore; result: Changes | null }
  }
  interface ProjectTasks {
    'map/vanilla/read': { args: OfMap; result: boolean }
  }
}
