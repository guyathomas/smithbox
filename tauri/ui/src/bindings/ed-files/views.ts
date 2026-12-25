// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { AppError, ErrorCode } from '../contract'

/**
 * An editor that can show a file.
 */
export type FileOpens = { 
/**
 * The key of the editor's name.
 */
title: string, 
/**
 * The link to the file. That of the Texture Editor ends with a slash, after which the name of a texture can come.
 */
link: string, };

/**
 * Where a file comes from.
 */
export type FileOrigin = "Game" | "Override" | "ProjectOnly";

/**
 * A row that the list scrolls to.
 */
export type FileReveal = { id: number, 
/**
 * Another number each time, also for the same row.
 */
round: number, };

/**
 * What the page shows beside the lists.
 */
export type FileViewState = { 
/**
 * The path of the selected folder.
 */
folder: string | null, 
/**
 * How many files are selected.
 */
picked: number, file: ShownFile | null, reveal: FileReveal | null, };

export type GoToFile = { view: number, 
/**
 * Of a file or a folder.
 */
path: string, 
/**
 * The entry of the file to select.
 */
key: string | null, };

export type OfFileView = { view: number, };

export type ReadFile = { 
/**
 * Whether there are entries, so that the page has a list of them.
 */
hasEntries: boolean, hasTextures: boolean, pickedEntries: number, 
/**
 * The key of the shown entry.
 */
entry: string | null, 
/**
 * The name of the shown texture.
 */
texture: string | null, 
/**
 * Another one when something else is to be previewed.
 */
preview: string, 
/**
 * Where it is read from, its size, its format and how many entries it has, each if it is known.
 */
lines: Array<string>, 
/**
 * As stored, in bytes.
 */
size: number | null, 
/**
 * There is a copy that the file manager can show.
 */
isOnDisk: boolean, 
/**
 * Why there are no entries.
 */
error: AppError | null, };

export type ShownFile = { id: number, path: string, 
/**
 * `c2010.chrbnd`
 */
name: string, 
/**
 * `c2010`
 */
stem: string, origin: FileOrigin, bookmarked: boolean, 
/**
 * The editor that can show it, if the project has that.
 */
opens: FileOpens | null, 
/**
 * Null while `file/view/read` has to be run for the view.
 */
read: ReadFile | null, };

export type ToggleFileRow = { view: number, 
/**
 * A folder, or an entry of the shown file.
 */
id: number, open: boolean, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'file/views': 'query',
  'file/view/open': 'edit',
  'file/view/close': 'edit',
  'file/view/activate': 'edit',
  'file/view/state': 'query',
  'file/view/toggle': 'edit',
  'file/view/go': 'edit',
  'file/view/reveal': 'edit',
  'file/view/read': 'task',
  'file/update': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'file/views': { args: null; result: Array<number> }
    'file/view/open': { args: null; result: number }
    'file/view/close': { args: OfFileView; result: null }
    'file/view/activate': { args: OfFileView; result: null }
    'file/view/state': { args: OfFileView; result: FileViewState }
    'file/view/toggle': { args: ToggleFileRow; result: null }
    'file/view/go': { args: GoToFile; result: boolean }
    'file/view/reveal': { args: OfFileView; result: null }
  }
  interface ProjectTasks {
    'file/view/read': { args: OfFileView; result: null }
    'file/update': { args: boolean; result: null }
  }
}
