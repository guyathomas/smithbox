// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { DocId, ListId, ListInfo, ListRow, ListWindow, VanillaStatus } from '../contract'

export type FindInList = { list: ListId, text: string, 
/**
 * Where to begin. The search goes on from the top after the last row.
 */
from: number, };

export type IndexInList = { list: ListId, id: number, };

export type ListArgs = { list: ListId, };

export type OpenList = { source: string, args: unknown, };

export type RefreshList = { list: ListId, 
/**
 * Null keeps those the list has.
 */
args: unknown, };

export type SelectInList = { list: ListId, rows: SelectRows, mode: SelectMode, };

export type SelectMode = "Replace" | "Add" | "Toggle";

/**
 * Rows by id, because the page may show an older version of the list.
 */
export type SelectRows = { "kind": "One", id: number, } | { "kind": "Range", from: number, to: number, } | { "kind": "All" } | { "kind": "Nothing" };

export type WindowOfList = { list: ListId, first: number, count: number, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'list/open': 'query',
  'list/refresh': 'query',
  'list/window': 'query',
  'list/close': 'query',
  'list/index': 'query',
  'list/find': 'query',
  'list/select': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'list/open': { args: OpenList; result: ListInfo }
    'list/refresh': { args: RefreshList; result: ListInfo }
    'list/window': { args: WindowOfList; result: ListWindow }
    'list/close': { args: ListArgs; result: null }
    'list/index': { args: IndexInList; result: number | null }
    'list/find': { args: FindInList; result: number | null }
    'list/select': { args: SelectInList; result: null }
  }
}
