// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { DocId } from '../contract'

export type AnimationChoice = { "kind": "Clothes", outfit: Dressing, } | { "kind": "Transition", preview: Transition | null, } | { "kind": "Ik", reach: boolean, keepEnd: boolean, };

export type AnimationPicture = { docs: Array<DocId>, ticket: number, clip: number | null, model: string | null, loaded: boolean, rigged: boolean, frames: number, frameDuration: number, lead: number, blend: number, hold: number | null, warning: string | null, comparisonMissing: boolean, composite: boolean, outfit: Dressing, parts: Array<NamedPart>, };

export type Choose = { viewport: ViewportId, choice: AnimationChoice, };

/**
 * Preserve both tabs when a user switches between them. The six entries are in Slot::ALL order.
 */
export type Dressing = { row: number | null, individual: boolean, female: boolean, parts: [string | null, string | null, string | null, string | null, string | null, string | null], };

export type NamedPart = { name: string, alias: string, };

export type Pose = { viewport: ViewportId, ticket: number, clip: number, at: number, scale: number, };

export type Sync = { viewport: ViewportId, reload: boolean, };

export type Transition = { clip: number, before: number, frames: number, blend: number, };

export type ViewportId = number;

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'animation/viewport/open': 'task',
  'animation/viewport/sync': 'task',
  'animation/viewport/pose': 'edit',
  'animation/viewport/choose': 'edit',
  'animation/viewport/frame': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'animation/viewport/pose': { args: Pose; result: null }
    'animation/viewport/choose': { args: Choose; result: null }
    'animation/viewport/frame': { args: ViewportId; result: null }
  }
  interface ProjectTasks {
    'animation/viewport/open': { args: null; result: ViewportId }
    'animation/viewport/sync': { args: Sync; result: AnimationPicture }
  }
}
