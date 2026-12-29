// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { DocId } from '../contract'

export type Action = { "kind": "Map", id: DocId, } | { "kind": "Select", index: number, } | { "kind": "Create" } | { "kind": "NewType", multi: boolean, } | { "kind": "Type", multi: boolean, } | { "kind": "Center", point: [number, number, number], } | { "kind": "Size", point: [number, number, number], } | { "kind": "Rotate", point: [number, number, number], } | { "kind": "Reset" } | { "kind": "Duplicate" } | { "kind": "Delete" } | { "kind": "FitGrid" } | { "kind": "Frame" } | { "kind": "InFront" } | { "kind": "Around" } | { "kind": "Edit", enabled: boolean, } | { "kind": "Place" };

export type BoxInfo = { kind: number, cell: number, center: [number, number, number], size: [number, number, number], rotation: [number, number, number], mirrored: boolean, outside: boolean, };

export type Document = { origin: [number, number, number], depth: number, size: number, modified: boolean, entries: Array<BoxInfo>, };

export type Hover = { map: string, index: number, };

export type Info = { view: number, revision: number, maps: Array<[DocId, string]>, current: DocId | null, document: Document | null, selected: number | null, editing: boolean, placing: boolean, multi: boolean, missed: boolean, viewport: boolean, can_fit: boolean, };

export type Request = { view: number, revision: number, action: Action, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'map/forbidden/supported': 'query',
  'map/forbidden/page': 'edit',
  'map/forbidden/edit': 'edit',
  'map/forbidden/hide': 'edit',
  'map/forbidden/overlay': 'query',
  'map/forbidden/hover': 'query',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'map/forbidden/supported': { args: null; result: boolean }
    'map/forbidden/page': { args: number; result: Info }
    'map/forbidden/edit': { args: Request; result: Info }
    'map/forbidden/hide': { args: number; result: null }
    'map/forbidden/overlay': { args: number; result: null }
    'map/forbidden/hover': { args: number; result: Hover | null }
  }
}
