// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { DocId } from '../contract'

export type BehaviorChoice = { "kind": "Character", name: string | null, } | { "kind": "Clothes", outfit: Dressing, } | { "kind": "Play", animation: string, } | { "kind": "Frame" };

export type BehaviorPicture = { docs: Array<DocId>, character: string | null, loaded: boolean, requested: string | null, missing: boolean, clips: Array<ViewerClip>, warning: string | null, composite: boolean, outfit: Dressing, parts: Array<NamedPart>, };

export type Choose = { viewport: ViewportId, choice: BehaviorChoice, };

/**
 * Preserve both tabs when a user switches between them. The six entries are in Slot::ALL order.
 */
export type Dressing = { row: number | null, individual: boolean, female: boolean, parts: [string | null, string | null, string | null, string | null, string | null, string | null], };

export type NamedPart = { name: string, alias: string, };

export type Open = { view: number, };

export type Sync = { viewport: ViewportId, reload: boolean, };

export type ViewerCharacter = { name: string, alias: string, };

export type ViewerClip = { animation: string, clip: string, };

export type ViewportId = number;

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'behavior/viewport/characters': 'query',
  'behavior/viewport/open': 'task',
  'behavior/viewport/sync': 'task',
  'behavior/viewport/choose': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'behavior/viewport/characters': { args: null; result: Array<ViewerCharacter> }
    'behavior/viewport/choose': { args: Choose; result: null }
  }
  interface ProjectTasks {
    'behavior/viewport/open': { args: Open; result: ViewportId }
    'behavior/viewport/sync': { args: Sync; result: BehaviorPicture }
  }
}
