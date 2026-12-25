// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type FailedUnpack = { path: string, error: string, };

/**
 * A folder of the game that can be chosen. `/` stands for the files beside the folders.
 */
export type UnpackFolder = { name: string, files: number, };

export type UnpackRequest = { 
/**
 * Names of [`UnpackFolder`]s.
 */
folders: Array<string>, };

export type UnpackState = { running: UnpackWork | null, 
/**
 * How the last one went.
 */
summary: string | null, 
/**
 * The files that couldn't be unpacked, and why.
 */
failed: Array<FailedUnpack>, };

export type UnpackWork = "Unpacking" | "Deleting";

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'file/unpack/folders': 'query',
  'file/unpack/state': 'query',
  'file/unpack/folder': 'task',
  'file/unpack': 'task',
  'file/unpack/question': 'task',
  'file/unpack/delete': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'file/unpack/folders': { args: null; result: Array<UnpackFolder> }
    'file/unpack/state': { args: null; result: UnpackState }
  }
  interface ProjectTasks {
    'file/unpack/folder': { args: null; result: string }
    'file/unpack': { args: UnpackRequest; result: null }
    'file/unpack/question': { args: null; result: string }
    'file/unpack/delete': { args: null; result: null }
  }
}
