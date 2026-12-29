// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { DocId } from '../contract'

export type Assign = { view: number, doc: DocId, choices: Dressing, };

/**
 * Preserve both tabs when a user switches between them. The six entries are in Slot::ALL order.
 */
export type Dressing = { row: number | null, individual: boolean, female: boolean, parts: [string | null, string | null, string | null, string | null, string | null, string | null], };

export type MaskChoice = { index: number, id: number, };

export type NamedPart = { name: string, alias: string, };

export type PreviewSubject = { doc: DocId, name: string, parent: string, composite: boolean, choices: Dressing, parts: Array<NamedPart>, masks: MaskChoice | null, };

export type Toggle = { view: number, doc: DocId, choice: MaskChoice | null, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'model/preview/subject': 'query',
  'model/preview/dress': 'edit',
  'model/preview/masks': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'model/preview/subject': { args: number; result: PreviewSubject | null }
    'model/preview/dress': { args: Assign; result: null }
    'model/preview/masks': { args: Toggle; result: null }
  }
}
