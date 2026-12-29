// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { ChangedIds, Changes, DocId, Reveal } from '../contract'

export type AsText = { param: DocId, text: RowText, };

export type Link = { field: string, param: string, id: number, uid: number | null, label: string, };

export type Listed = { param: DocId, };

export type Paste = { param: DocId, place: PastePlace, select: boolean, };

export type PastePlace = { "kind": "Offset", offset: string, } | { "kind": "AfterSelection" };

export type Properties = { source: Row | null, 
/**
 * None on a spell. Zero or negative for a bullet without an attack.
 */
attack: number | null, 
/**
 * The simulated one is always first.
 */
attacks: Array<Row>, links: Array<Link>, docs: Array<DocId>, version: number, };

export type Row = { param: string, uid: number, id: number, label: string, };

export type RowText = "Ids" | "Names" | "IdsAndNames";

export type Search = { text: string, exact: boolean, };

export type Selection = { total: number, rows: Array<number>, active: number | null, id: number | null, name: string, version: number, docs: Array<DocId>, };

export type Shown = { param: DocId, text: string, exact: boolean, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'projectile/rows/selection': 'query',
  'projectile/rows/list': 'edit',
  'projectile/rows/select-all': 'edit',
  'projectile/rows/delete': 'edit',
  'projectile/rows/paste': 'edit',
  'projectile/rows/text': 'query',
  'projectile/search': 'query',
  'projectile/search-fields': 'edit',
  'projectile/properties': 'query',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'projectile/rows/selection': { args: Listed; result: Selection }
    'projectile/rows/list': { args: Listed; result: null }
    'projectile/rows/select-all': { args: Shown; result: null }
    'projectile/rows/delete': { args: Shown; result: Changes | null }
    'projectile/rows/paste': { args: Paste; result: Changes }
    'projectile/rows/text': { args: AsText; result: string }
    'projectile/search': { args: null; result: Search }
    'projectile/search-fields': { args: Search; result: null }
    'projectile/properties': { args: null; result: Properties }
  }
}
