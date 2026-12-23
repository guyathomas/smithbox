// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { ChangedIds, Changes, DocId, HistoryId, Reveal, StepId } from '../contract'

export type StepInfo = { id: StepId, name: string, details: string | null, };

export type StepOf = { step: StepId, editor: string, view: number, };

/**
 * A history changes with every `doc-changed` whose cause names it, and with `view-changed` `History` of its view.
 */
export type Steps = { version: number, 
/**
 * Why nothing can be edited, undone or redone right now.
 */
refused: string | null, 
/**
 * The latest first.
 */
undo: Array<StepInfo>, 
/**
 * The next one first.
 */
redo: Array<StepInfo>, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'edit/undo': 'edit',
  'edit/redo': 'edit',
  'edit/undo-to': 'edit',
  'edit/redo-to': 'edit',
  'edit/steps': 'query',
  'live/cancel': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'edit/undo': { args: HistoryId; result: Changes | null }
    'edit/redo': { args: HistoryId; result: Changes | null }
    'edit/undo-to': { args: StepOf; result: Changes }
    'edit/redo-to': { args: StepOf; result: Changes }
    'edit/steps': { args: HistoryId; result: Steps }
    'live/cancel': { args: HistoryId; result: null }
  }
}
