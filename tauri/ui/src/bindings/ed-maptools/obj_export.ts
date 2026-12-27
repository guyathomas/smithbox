// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type MapObjExportArgs = { view: number, };

export type MapObjExportReport = { 
/**
 * What was written, and how much of it had to be left out.
 */
text: string, 
/**
 * What went wrong, or why something was left out.
 */
notes: Array<string>, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'map/obj-export/selected': 'query',
  'map/obj-export/run': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'map/obj-export/selected': { args: MapObjExportArgs; result: number }
  }
  interface ProjectTasks {
    'map/obj-export/run': { args: MapObjExportArgs; result: MapObjExportReport }
  }
}
