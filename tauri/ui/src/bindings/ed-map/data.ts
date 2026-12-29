// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { ChangedIds, Changes, DocId, Reveal, VanillaStatus } from '../contract'

export type Changed = { object: number, name: string, status: VanillaStatus, };

export type DataCell = { value: string, editable: boolean, };

export type DataClass = { kind: EntityKind, name: string, };

export type DataGroup = { kind: EntityKind, count: number, types: Array<DataType>, };

export type DataInfo = { map: DocId, name: string, alias: string, groups: Array<DataGroup>, selected: Array<number>, follow: DataClass | null, needsVanilla: boolean, };

export type DataRandomRow = { row: number, parts: number, slots: number | null, };

export type DataRow = { object: number | null, index: number, name: string, alias: string, entityId: string | null, issues: Array<string>, error: boolean, usedBy: number, status: VanillaStatus, cells: Array<DataCell>, };

export type DataTable = { key: string, columns: Array<string>, available: Array<string>, rows: Array<DataRow>, selected: Array<number>, total: number, start: number, custom: boolean, };

export type DataType = { name: string, count: number, create: boolean, };

export type DataVariation = { variation: number, parts: number, lots: number | null, };

/**
 * What an object of a map is (`MsbEntityType`). The names are in links and settings.
 */
export type EntityKind = "MapRoot" | "Editor" | "Part" | "Region" | "Event" | "Models" | "Routes" | "Layers" | "Light" | "PartPose" | "DS2Generator" | "DS2GeneratorRegist" | "DS2Event" | "DS2EventLocation" | "DS2ObjectInstance" | "AutoInvadePoint" | "LightAtlas" | "LightProbeVolume" | "Navmesh" | "AssetConfiguration" | "MultiPlayerWall" | "MapLimitArea" | "MapLimitEdge" | "FogVolume";

export type MapDataView = { view: number, };

export type ModelUse = { object: number, name: string, count: number, };

export type Overview = { issues: Array<Problem>, errors: number, warnings: number, uniqueIds: number, minimum: string | null, maximum: string | null, gaps: Array<[string, string]>, mostUsed: Array<ModelUse>, unused: Array<ModelUse>, changes: Array<Changed>, removed: number, placed: number, always: number, variations: Array<DataVariation>, randomRows: Array<DataRandomRow>, };

export type OverviewOf = { view: number, map: DocId, };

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

export type SetData = { view: number, map: DocId, 
/**
 * The objects in this class selected when the field gained focus.
 */
objects: Array<number>, path: string, text: string, };

export type Severity = "Error" | "Warning";

export type TableOf = { view: number, map: DocId, class: DataClass, text: string, exact: boolean, issues: boolean, changed: boolean, 
/**
 * Empty for the file order. A path, or #name, #alias, #issues or #used.
 */
sort: string, descending: boolean, start: number, count: number, 
/**
 * If still present, return the page with this object.
 */
follow: number | null, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'map/data/info': 'query',
  'map/data/table': 'query',
  'map/data/set': 'edit',
  'map/data/overview': 'query',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'map/data/info': { args: MapDataView; result: DataInfo | null }
    'map/data/table': { args: TableOf; result: DataTable }
    'map/data/set': { args: SetData; result: Changes | null }
    'map/data/overview': { args: OverviewOf; result: Overview }
  }
}
