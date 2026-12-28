// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type Export = { view: number, objects: Array<number>, path: string, replace: boolean, };

export type ExtractionSelection = { objects: Array<number>, path: string, };

export type Report = { path: string, parts: number, textures: number, warnings: Array<string>, text: string, };

export type View = { view: number, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'map/extract/selection': 'query',
  'map/extract/export': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'map/extract/selection': { args: View; result: ExtractionSelection }
  }
  interface ProjectTasks {
    'map/extract/export': { args: Export; result: Report }
  }
}
