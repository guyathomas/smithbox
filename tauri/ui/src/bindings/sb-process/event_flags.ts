// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { DocId } from '../contract'

/**
 * One flag, for the field to change it and wherever else an editor shows one.
 */
export type EventFlagDetails = { 
/**
 * In the running game. Null when it isn't watched, or the game doesn't store the flag.
 */
on: boolean | null, 
/**
 * By the running game, or else by the lists of the project. Null when neither knows.
 */
stored: boolean | null, 
/**
 * Its range and what that is for. Null without the lists, which only Elden Ring has.
 */
summary: string | null, tooltip: string | null, version: number, docs: Array<DocId>, };

/**
 * How the game is read. The same in every editor.
 */
export type EventFlagOptions = { paused: boolean, 
/**
 * In milliseconds.
 */
interval: number, };

/**
 * The connection to the game's flags. No event says that it changed: every tool that shows it asks the game in turns, with
 * `event-flags/poll`, which answers this.
 */
export type EventFlagState = { 
/**
 * Whether the program knows where this game has its flags.
 */
supported: boolean, 
/**
 * Why no game can be reached on this system.
 */
unavailable: string | null, status: EventFlagStatus, 
/**
 * The status for the user. Empty before the game was looked for.
 */
message: string, options: EventFlagOptions, 
/**
 * When the flags were read first, in Unix time in milliseconds. Null while none are watched.
 */
since: number | null, 
/**
 * How many flags the game stores. 0 before that is known.
 */
stored: number, 
/**
 * Ranges of flags that aren't shown, because nobody knows their IDs.
 */
skipped: number, 
/**
 * Changed bits that belong to no flag.
 */
unknown: number, lastWrite: EventFlagWrite | null, 
/**
 * Goes up when any of this, a flag or the history changes. Not when only time has passed.
 */
version: number, };

export type EventFlagStatus = "Idle" | "NotRunning" | "Failed" | "NotFound" | "NoCharacter" | "Watching";

export type EventFlagView = "Changed" | "Log" | "On" | "Named" | "Range";

/**
 * How the last attempt to change a flag ended.
 */
export type EventFlagWrite = { message: string, failed: boolean, };

export type EventFlagsArgs = { view: EventFlagView, 
/**
 * `1000-1999`, a number, or part of a name or a range's description.
 */
filter: string, };

export type FlagArgs = { flag: number, };

/**
 * What to say above the list.
 */
export type FoundFlags = { count: number, 
/**
 * There are more than are listed.
 */
truncated: boolean, 
/**
 * The view of a range needs one in the filter.
 */
needsRange: boolean, version: number, docs: Array<DocId>, };

export type SetFlag = { flag: number, on: boolean, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'event-flags/state': 'query',
  'event-flags/poll': 'task',
  'event-flags/options': 'edit',
  'event-flags/reset-baseline': 'edit',
  'event-flags/clear-history': 'edit',
  'event-flags/detach': 'task',
  'event-flags/write': 'task',
  'event-flags/flag': 'query',
  'event-flags/found': 'query',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'event-flags/state': { args: null; result: EventFlagState }
    'event-flags/options': { args: EventFlagOptions; result: EventFlagState }
    'event-flags/reset-baseline': { args: null; result: EventFlagState }
    'event-flags/clear-history': { args: null; result: EventFlagState }
    'event-flags/flag': { args: FlagArgs; result: EventFlagDetails }
    'event-flags/found': { args: EventFlagsArgs; result: FoundFlags }
  }
  interface ProjectTasks {
    'event-flags/poll': { args: null; result: EventFlagState }
    'event-flags/detach': { args: null; result: EventFlagState }
    'event-flags/write': { args: SetFlag; result: EventFlagState }
  }
}
