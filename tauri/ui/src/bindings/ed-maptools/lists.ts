// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { AppError, DocId, ErrorCode, FailedFile, SaveReport } from '../contract'

export type Change = { "Raw": { value: string, } } | { "AddLine": { at: number | null, value: string, } } | { "Line": { row: number, path: string, comment: string, } } | { "Enable": { row: number, enabled: boolean, } } | { "Remove": { row: number, map: string | null, } } | { "Move": { row: number, to: number, map: string | null, } } | { "Duplicate": { row: number, map: string | null, } } | { "AddMap": { map: string, block: number, } } | { "RemoveMap": { map: string, } } | { "Generate": { map: string | null, } } | { "AddToken": { map: string, id: number, at: number | null, } } | { "Token": { map: string, row: number, id: number, } } | "Assign" | { "Thread": { row: number, index: number, slots: [number, number, number], } };

export type Create = { "Entry": { source: Revision, name: string, } } | { "Threads": { mission: number, template: DocId | null, } };

export type EditList = { view: number, target: Revision, change: Change, };

/**
 * A kind-wide action can only affect the documents that the page showed as dirty.
 * Recheck the whole set before touching the first document.
 */
export type Group = { kind: ListKind, revisions: Array<Revision>, };

export type Import = { view: number, target: Revision, path: string, blank: boolean, };

export type ListFile = { name: string, path: string, map: string | null, doc: DocId | null, version: number | null, mission_name: string | null, dirty: boolean, };

export type ListKind = "Load" | "Entry" | "Tokens" | "Threads";

export type ListMap = { map: string, alias: string, block: number | null, count: number, loaded: number | null, matches: boolean, missing: number, past: number, };

export type ListPage = { doc: DocId, requested_map: string | null, version: number, dirty: boolean, new: boolean, owner: Owner | null, maps: Array<ListMap>, rows: Array<Row>, total: number, text: string | null, default_path: string | null, };

export type Object = { doc: DocId, view: number, id: number, name: string, };

export type OfKind = { kind: ListKind, };

export type OpenList = { kind: ListKind, path: string, };

export type Owner = { map: string, alias: string, loaded: boolean, object: Object | null, invasion: number | null, assumed: boolean, default: boolean, };

export type Revision = { doc: DocId, version: number, };

export type Row = { "kind": "Load", row: number, path: string, comment: string, enabled: boolean | null, } | { "kind": "Entry", row: number, path: string, value: string, source: string | null, blank: boolean, } | { "kind": "Tokens", row: number, id: number, enemy: Object | null, expected: number | null, param_loaded: boolean, name: string | null, } | { "kind": "Threads", row: number, map: string, index: number, slots: [number, number, number], enemy: Object | null, };

export type Show = { doc: DocId, map: string | null, filter: string, start: number, count: number, raw: boolean, hide_blank: boolean, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'map/lists/files': 'query',
  'map/lists/show': 'query',
  'map/lists/open': 'task',
  'map/lists/create': 'edit',
  'map/lists/edit': 'edit',
  'map/lists/import': 'task',
  'map/lists/revert': 'edit',
  'map/lists/save': 'task',
  'map/lists/save-kind': 'task',
  'map/lists/revert-kind': 'edit',
  'map/lists/blocks': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'map/lists/files': { args: OfKind; result: Array<ListFile> }
    'map/lists/show': { args: Show; result: ListPage }
    'map/lists/create': { args: Create; result: DocId }
    'map/lists/edit': { args: EditList; result: null }
    'map/lists/revert': { args: Revision; result: null }
    'map/lists/revert-kind': { args: Group; result: null }
  }
  interface ProjectTasks {
    'map/lists/open': { args: OpenList; result: DocId }
    'map/lists/import': { args: Import; result: string | null }
    'map/lists/save': { args: Revision; result: SaveReport }
    'map/lists/save-kind': { args: Group; result: SaveReport }
    'map/lists/blocks': { args: null; result: { [key in string]: number } }
  }
}
