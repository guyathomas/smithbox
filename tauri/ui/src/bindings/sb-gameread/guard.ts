// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { DocId } from '../contract'

/**
 * Include the held revision displayed by the window. Older callers send just paths.
 */
export type GameReadDecision = { files: Array<string>, review: number, } | Array<string>;

/**
 * What the last save of each file found. The findings are the list `game-read/findings`.
 */
export type GameReadSaves = { version: number, docs: Array<DocId>, 
/**
 * False for a game whose reading rules aren't known.
 */
isChecked: boolean, 
/**
 * The files with findings.
 */
count: number, 
/**
 * Those of them that weren't written.
 */
held: Array<string>, 
/**
 * Revision of the exact held saves, including any replacement at the same path.
 */
review?: number, 
/**
 * Additional files in the same independent transactions.
 */
companions?: Array<string>, 
/**
 * Approving these files requires repeating the originating tool action.
 */
retry?: Array<string>, 
/**
 * Approved for a single recheck by their originating tools.
 */
approved?: Array<string>, 
/**
 * Not null when a save found something new that the user should see. The page then shows its window and gives the number to
 * `game-read/noticed`.
 */
attention: number | null, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'game-read/saves': 'query',
  'game-read/noticed': 'edit',
  'game-read/drop-held': 'edit',
  'game-read/save-held': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'game-read/saves': { args: null; result: GameReadSaves }
    'game-read/noticed': { args: number; result: null }
    'game-read/drop-held': { args: GameReadDecision; result: GameReadSaves }
  }
  interface ProjectTasks {
    'game-read/save-held': { args: GameReadDecision; result: GameReadSaves }
  }
}
