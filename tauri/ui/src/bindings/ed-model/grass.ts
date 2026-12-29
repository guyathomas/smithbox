// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { DocId } from '../contract'

export type Counts = { vertices: number, faces: number, volumes: number, };

export type Inspect = { view: number, id: DocId, angle: number, };

export type Make = { request: Inspect, version: number, meshes: Array<number>, densities: [number, number, number, number, number, number], };

export type MeshInfo = { object: number, material: string, total: number, kept: number, };

export type Overview = { id: DocId, version: number, name: string, angle: number, unavailable: string | null, file: string, created: boolean, existing: Counts | null, worldTile: boolean, meshes: Array<MeshInfo>, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'model/grass/available': 'query',
  'model/grass/inspect': 'task',
  'model/grass/build': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'model/grass/available': { args: null; result: boolean }
  }
  interface ProjectTasks {
    'model/grass/inspect': { args: Inspect; result: Overview }
    'model/grass/build': { args: Make; result: Counts }
  }
}
