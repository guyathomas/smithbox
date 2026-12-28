// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { DocId } from '../contract'

export type Export = { selection: Pick, name: string, tags: string, };

export type Import = { view: number, instance: number, target: MapTarget, stamp: Snapshot, };

export type Imported = { added: number, renamed: number, };

export type Item = { stamp: Snapshot, name: string, tags: Array<string>, game: ProjectType, };

export type Library = { items: Array<Item>, errors: Array<string>, directory: string, };

export type MapTarget = { map: DocId, name: string, version: number, };

export type Pick = { view: number, instance: number, objects: Array<number>, sources: Array<MapTarget>, };

export type Preview = { item: Item, objects: Array<[string, string]>, };

/**
 * The game of a project. In files and on the page it is the number the C# program uses.
 */
export type ProjectType = number;

export type Snapshot = { source: Source, digest: [number, number, number, number, number, number, number, number, number, number, number, number, number, number, number, number, number, number, number, number, number, number, number, number, number, number, number, number, number, number, number, number], };

export type Source = { "kind": "Library", file: string, } | { "kind": "External", path: string, };

export type View = { game: ProjectType, active: DocId | null, maps: Array<MapTarget>, selection: Pick, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'map/prefab/supported': 'query',
  'map/prefab/view': 'query',
  'map/prefab/list': 'task',
  'map/prefab/inspect': 'task',
  'map/prefab/remove': 'task',
  'map/prefab/export': 'task',
  'map/prefab/import': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'map/prefab/supported': { args: null; result: boolean }
    'map/prefab/view': { args: number; result: View }
  }
  interface ProjectTasks {
    'map/prefab/list': { args: null; result: Library }
    'map/prefab/inspect': { args: Source; result: Preview }
    'map/prefab/remove': { args: Snapshot; result: string }
    'map/prefab/export': { args: Export; result: number }
    'map/prefab/import': { args: Import; result: Imported }
  }
}
