// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { DocId } from '../contract'

export type Applied = { created: number | null, changed: number, model: string, };

export type Assigned = { identifier: number, object: number, name: string, alias: string, };

export type Category = "Character" | "Asset" | "MapPiece" | "Collision";

export type Choose = { stamp: Stamp, category: Category, id: string, source: string | null, };

export type Comparison = { source: Current, available: boolean, modified: Array<Row>, added: Array<Row>, removed: Array<Removed>, };

export type Connections = { map: string, alias: string, targets: number, areas: number, max_targets: number, max_areas: number, outgoing: Array<Group>, incoming: Array<Group>, summary: Summary | null, };

export type Current = { view: number, map: DocId, name: string, revision: number, };

export type Focus = { view: number, objects: Array<number>, };

export type Group = { map: string, alias: string, view: number | null, back: number | null, links: Array<Link>, };

export type Identifiers = { map: string, base: number, count: number, assigned: Array<Assigned>, };

export type Link = { object: number | null, name: string, collision: string | null, state: number, inverted: boolean, };

export type Models = { stamp: Stamp, map: string, folder: string | null, create: boolean, categories: Array<Category>, matching: Array<number>, update_number: boolean, collisions: Array<string>, };

export type PieceFolder = { map: string, alias: string, };

export type Removed = { kind: string, name: string, place: number, };

export type Restore = { source: Current, place: number, };

export type Row = { kind: string, name: string, object: number, };

export type Stamp = { view: number, instance: number, target: DocId, versions: Array<[DocId, number]>, selection: Array<number>, };

export type Summary = { read: number, count: number, failed: Array<string>, seconds: number, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'map/browser/focus': 'edit',
  'map/browser/identifiers': 'query',
  'map/browser/models': 'query',
  'map/browser/piece-folders': 'query',
  'map/browser/choose': 'edit',
  'map/browser/connections-supported': 'query',
  'map/browser/connections': 'query',
  'map/browser/scan': 'task',
  'map/browser/current': 'query',
  'map/browser/compare': 'task',
  'map/browser/restore': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'map/browser/focus': { args: Focus; result: null }
    'map/browser/identifiers': { args: number; result: Identifiers | null }
    'map/browser/models': { args: number; result: Models | null }
    'map/browser/piece-folders': { args: null; result: Array<PieceFolder> }
    'map/browser/choose': { args: Choose; result: Applied }
    'map/browser/connections-supported': { args: null; result: boolean }
    'map/browser/connections': { args: number; result: Connections | null }
    'map/browser/current': { args: number; result: Current | null }
    'map/browser/restore': { args: Restore; result: null }
  }
  interface ProjectTasks {
    'map/browser/scan': { args: null; result: null }
    'map/browser/compare': { args: Current; result: Comparison }
  }
}
