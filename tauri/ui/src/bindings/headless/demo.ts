// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { DocId, ProjectId } from '../contract'

export type AddSlowly = { amount: number, steps: number, };

export type NumberInfo = { text: string, version: number, docs: Array<DocId>, };

export type SetNumber = { text: string, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'test/opened': 'query',
  'test/count-opened': 'edit',
  'test/open': 'task',
  'test/number': 'query',
  'test/set-number': 'edit',
  'test/add-slowly': 'task',
  'test/bytes': 'query',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'test/number': { args: null; result: NumberInfo }
    'test/set-number': { args: SetNumber; result: null }
    'test/bytes': { args: number; result: ArrayBuffer }
  }
  interface ProjectTasks {
    'test/add-slowly': { args: AddSlowly; result: number }
  }
  interface AppCommands {
    'test/opened': { args: null; result: number }
    'test/count-opened': { args: null; result: number }
  }
  interface AppTasks {
    'test/open': { args: number; result: ProjectId }
  }
}
