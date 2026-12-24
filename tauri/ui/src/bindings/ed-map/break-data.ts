// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { AppError, ErrorCode, FailedFile } from '../contract'

/**
 * What [`generate`] did.
 */
export type BreakDataReport = { 
/**
 * The maps of which a file was written.
 */
written: Array<string>, 
/**
 * How many were looked at.
 */
maps: number, failed: Array<FailedFile>, warnings: Array<string>, };

export type GenerateBreakData = { 
/**
 * The names of maps, open or not. Null for all maps of the project.
 */
maps: Array<string> | null, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'map/break-data/available': 'query',
  'map/break-data/generate': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'map/break-data/available': { args: null; result: boolean }
  }
  interface ProjectTasks {
    'map/break-data/generate': { args: GenerateBreakData; result: BreakDataReport }
  }
}
