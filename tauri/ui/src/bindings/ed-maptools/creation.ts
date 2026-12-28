// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { DocId, HistoryId } from '../contract'

export type BlankRequest = { target: CreationTarget, destination: Destination, };

export type Catalog = { class: string | null, categories: Array<[string, number]>, matches: Array<GridModel>, };

export type CloseTemplate = { view: number, id: number, };

export type CreationTarget = { view: number, instance: number, map: DocId, version: number, };

export type Destination = { kind: EntityKind, class: string, parent: number | null, file: string | null, };

/**
 * What an object of a map is (`MsbEntityType`). The names are in links and settings.
 */
export type EntityKind = "MapRoot" | "Editor" | "Part" | "Region" | "Event" | "Models" | "Routes" | "Layers" | "Light" | "PartPose" | "DS2Generator" | "DS2GeneratorRegist" | "DS2Event" | "DS2EventLocation" | "DS2ObjectInstance" | "AutoInvadePoint" | "LightAtlas" | "LightProbeVolume" | "Navmesh" | "AssetConfiguration" | "MultiPlayerWall" | "MapLimitArea" | "MapLimitEdge" | "FogVolume";

export type FilterTemplate = { view: number, id: number, query: string, exact: boolean, };

export type Grid = { columns: number, rows: number, x: number, z: number, gap: number, };

export type GridModel = { id: string, model: string, alias: string, };

export type GridRequest = { query: Query, grid: Grid, expected: Array<[string, string]>, };

export type MapChoice = { target: CreationTarget, name: string, active: boolean, parts: Array<string>, regions: Array<string>, };

export type PointCommand = { "kind": "Configure", options: PointOptions, } | { "kind": "Arm" } | { "kind": "Cancel" } | { "kind": "At", point: [number, number, number], } | { "kind": "Orb" } | { "kind": "Clear" } | { "kind": "Place" };

export type PointOptions = { height: number, keep: boolean, auto_name: boolean, angles: [[number, number] | null, [number, number] | null, [number, number] | null], };

export type PointRequest = { target: CreationTarget, id: number, revision: number, action: PointCommand, };

export type PointStatus = { armed: boolean, point: [number, number, number] | null, options: PointOptions, missed: boolean, error: string | null, last: string | null, revision: number, };

export type Prepare = { target: CreationTarget, kind: EntityKind, class: string, copy: number | null, };

export type Query = { target: CreationTarget, source: Source, category: string | null, filter: string, exact: boolean, };

export type ShapeRequest = { view: number, id: number, shape: string, };

export type Source = "Characters" | "Assets";

export type TemplatePage = { id: number, history: HistoryId, map: DocId, kind: EntityKind, class: string, shape: string | null, shapes: Array<string>, selection: number | null, placement: PointStatus, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'map/create/template': 'edit',
  'map/create/template-status': 'query',
  'map/create/shape': 'edit',
  'map/create/filter': 'edit',
  'map/create/hide': 'edit',
  'map/create/point': 'edit',
  'map/create/maps': 'query',
  'map/create/targets': 'query',
  'map/create/blank': 'edit',
  'map/create/catalog': 'query',
  'map/create/grid': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'map/create/template': { args: Prepare; result: number }
    'map/create/template-status': { args: number; result: TemplatePage | null }
    'map/create/shape': { args: ShapeRequest; result: null }
    'map/create/filter': { args: FilterTemplate; result: null }
    'map/create/hide': { args: CloseTemplate; result: null }
    'map/create/point': { args: PointRequest; result: null }
    'map/create/maps': { args: number; result: Array<MapChoice> }
    'map/create/targets': { args: CreationTarget; result: Array<Destination> }
    'map/create/blank': { args: BlankRequest; result: number }
    'map/create/catalog': { args: Query; result: Catalog }
  }
  interface ProjectTasks {
    'map/create/grid': { args: GridRequest; result: Array<number> }
  }
}
