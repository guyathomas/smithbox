// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type SnapshotEntry = { container: string, model: string | null, shows: string | null, yaw: number, pitch: number, output: string, material: string | null, meshes: Array<number> | null, };

export type SnapshotPlan = { game: string, source: string, size: [number, number], yaw: number, pitch: number, fov: number, time: number, renderMode: number, entries: Array<SnapshotEntry>, oracle: boolean, };

export type SnapshotReport = { folder: string, results: Array<SnapshotResult>, };

export type SnapshotResult = { Container: string, Model: string | null, Image: string, Outcome: string, Dirty: boolean, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'model/snapshots/plan': 'query',
  'model/snapshots/run': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'model/snapshots/plan': { args: null; result: SnapshotPlan }
  }
  interface ProjectTasks {
    'model/snapshots/run': { args: null; result: SnapshotReport }
  }
}
