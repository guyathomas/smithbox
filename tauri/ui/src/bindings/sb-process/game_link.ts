// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { DocId } from '../contract'

export type CharacterReloaderInfo = { 
/**
 * Whether this game's characters can be reloaded.
 */
supported: boolean, 
/**
 * How many are in the list of those to reload.
 */
included: number, 
/**
 * Whether one is reloaded when its files change.
 */
watches: boolean, version: number, docs: Array<DocId>, };

export type GameLinkActivity = "ReloadingWorld" | "QuittingOut" | "ReloadingCharacters" | "Sending";

/**
 * The link to the running game, as the tools show it.
 */
export type GameLinkInfo = { 
/**
 * Whether this system can reach into a game at all.
 */
available: boolean, 
/**
 * Whether the program knows anything about this game. The rest means nothing without both.
 */
supported: boolean, state: GameLinkState, 
/**
 * The state for the user.
 */
message: string, 
/**
 * What is being done to the game right now. Nothing else can be until it is over.
 */
activity: GameLinkActivity | null, offersWorldReload: boolean, 
/**
 * Whether that saves first. Otherwise the last save is loaded, and what was done since is lost.
 */
worldReloadSaves: boolean, offersQuitOut: boolean, 
/**
 * How the last ones ended.
 */
lastWorldReload: string | null, lastQuitOut: string | null, version: number, docs: Array<DocId>, };

export type GameLinkState = "NotRunning" | "Attached" | "Failed";

export type IncludeCharacters = { 
/**
 * Rows of the list `game-link/characters`. Null: all characters, whatever the list is filtered by.
 */
characters: Array<number> | null, included: boolean, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'game-link/state': 'query',
  'game-link/reload-world': 'task',
  'game-link/quit-out': 'task',
  'game-link/detach': 'task',
  'game-link/character-reloader': 'query',
  'game-link/include-characters': 'edit',
  'game-link/watch-characters': 'edit',
  'game-link/reload-characters': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'game-link/state': { args: null; result: GameLinkInfo }
    'game-link/character-reloader': { args: null; result: CharacterReloaderInfo }
    'game-link/include-characters': { args: IncludeCharacters; result: null }
    'game-link/watch-characters': { args: boolean; result: null }
  }
  interface ProjectTasks {
    'game-link/reload-world': { args: null; result: null }
    'game-link/quit-out': { args: null; result: null }
    'game-link/detach': { args: null; result: null }
    'game-link/reload-characters': { args: null; result: null }
  }
}
