// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type Build = { view: number, force: boolean, };

export type Status = { building: boolean, failed: boolean, out_of_date: boolean, maps: number, done: number, total: number, map_parts: number, map_parts_fallback: number, map_parts_missing: number, map_parts_filtered: number, map_triangles: number, asset_placements: number, asset_models: number, asset_models_missing: number, asset_triangles: number, memory_bytes: number, milliseconds: number, errors: Array<string>, };

export type View = { view: number, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'map/collision-world/status': 'query',
  'map/collision-world/build': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'map/collision-world/status': { args: View; result: Status }
  }
  interface ProjectTasks {
    'map/collision-world/build': { args: Build; result: Status }
  }
}
