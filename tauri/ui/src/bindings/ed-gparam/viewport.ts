// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { DocId } from '../contract'

export type Choose = { viewport: ViewportId, action: MapAction, };

export type LightingPicture = { map: string | null, count: number, file: string | null, fileMap: string | null, hours: number, docs: Array<DocId>, supported: boolean, lit: boolean, };

export type MapAction = { "kind": "Load", map: string, } | { "kind": "Unload" } | { "kind": "Frame" };

export type MapFilter = { text: string, exact: boolean, };

export type MapList = { available: boolean, maps: Array<[string, string]>, };

export type Open = { view: number, };

export type Sync = { viewport: ViewportId, reload: boolean, };

export type ViewportId = number;

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'gparam/viewport/fields': 'query',
  'gparam/viewport/maps': 'query',
  'gparam/viewport/open': 'task',
  'gparam/viewport/sync': 'task',
  'gparam/viewport/choose': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'gparam/viewport/fields': { args: null; result: Array<[string, string]> }
    'gparam/viewport/maps': { args: MapFilter; result: MapList }
    'gparam/viewport/choose': { args: Choose; result: null }
  }
  interface ProjectTasks {
    'gparam/viewport/open': { args: Open; result: ViewportId }
    'gparam/viewport/sync': { args: Sync; result: LightingPicture }
  }
}
