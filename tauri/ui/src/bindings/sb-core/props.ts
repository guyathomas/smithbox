// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { Cell, ChangedIds, Changes, Choice, ColumnKind, Decoration, DocId, HistoryId, Options, PropertyColumn, PropertyEdit, PropertyRow, Reveal, Target, Widget } from '../contract'

/**
 * `props/edit` makes a step of it, `props/live` only shows it. Both answer null when nothing changes.
 */
export type EditOf = { target: Target, history: HistoryId, edit: PropertyEdit, };

export type OptionsOf = { source: string, name: string, };

export type Rows = { rows: Array<PropertyRow>, columns: Array<PropertyColumn>, version: number, docs: Array<DocId>, };

export type RowsOf = { target: Target, 
/**
 * The groups that aren't as they start: those the user opened, or closed where they start open.
 */
open: Array<string>, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'props/rows': 'query',
  'props/edit': 'edit',
  'props/live': 'edit',
  'props/options': 'query',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'props/rows': { args: RowsOf; result: Rows }
    'props/edit': { args: EditOf; result: Changes | null }
    'props/live': { args: EditOf; result: Changes | null }
    'props/options': { args: OptionsOf; result: Array<Choice> }
  }
}
