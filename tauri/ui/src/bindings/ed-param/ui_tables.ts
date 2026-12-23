// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { ChangedIds, Changes, DocId, Reveal } from '../contract'

export type AddGroup = { view: number, 
/**
 * As it was typed.
 */
id: string, };

export type CheckId = { param: DocId, 
/**
 * As it was typed.
 */
id: string, 
/**
 * The group that is to get it, which can also keep its own. Null for a new one.
 */
group: number | null, };

export type FreeId = { param: DocId, 
/**
 * Null for the first free one from 0 on.
 */
after: number | null, };

/**
 * `group` is the group's first row.
 */
export type OfGroup = { view: number, group: number, };

/**
 * An empty name takes the group's name away.
 */
export type RenameGroup = { group: number, name: string, };

export type SearchTables = { view: number, text: string, };

export type SetGroupId = { view: number, group: number, 
/**
 * As it was typed.
 */
id: string, };

/**
 * What is shown beside the list of groups. It changes with every `view-changed` of the view, with any document and with the
 * settings.
 */
export type TablePanel = { 
/**
 * Null when no param is shown, or a stay param is.
 */
param: DocId | null, paramName: string, state: TableState, 
/**
 * The first row of the group that is shown.
 */
group: number | null, search: string, 
/**
 * Why the search for rows doesn't work. Then every group is shown.
 */
searchError: string | null, 
/**
 * How many groups pass the search, and how many there are, as text.
 */
found: string, total: string, 
/**
 * Whether the rows have a chance to be rolled.
 */
hasWeights: boolean, version: number, docs: Array<DocId>, };

/**
 * What a param is to this panel.
 */
export type TableState = "None" | "Hidden" | "Shown";

export type TablesOf = { view: number, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'param/table/panel': 'query',
  'param/table/search': 'edit',
  'param/table/rename': 'edit',
  'param/table/set-id': 'edit',
  'param/table/add': 'edit',
  'param/table/duplicate': 'edit',
  'param/table/delete': 'edit',
  'param/table/delete-rows': 'edit',
  'param/table/free-id': 'query',
  'param/table/check-id': 'query',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'param/table/panel': { args: TablesOf; result: TablePanel }
    'param/table/search': { args: SearchTables; result: null }
    'param/table/rename': { args: RenameGroup; result: Changes | null }
    'param/table/set-id': { args: SetGroupId; result: Changes | null }
    'param/table/add': { args: AddGroup; result: Changes | null }
    'param/table/duplicate': { args: OfGroup; result: Changes | null }
    'param/table/delete': { args: OfGroup; result: Changes | null }
    'param/table/delete-rows': { args: TablesOf; result: Changes | null }
    'param/table/free-id': { args: FreeId; result: string }
    'param/table/check-id': { args: CheckId; result: string | null }
  }
}
