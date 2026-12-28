// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { ChangedIds, Changes, DocId, Reveal, Target } from '../contract'

export type CompareField = { view: number, 
/**
 * The name of the param that the view had when the user chose this.
 */
param: string, 
/**
 * Null for none.
 */
path: string | null, };

export type DescribeParamField = { row: number, path: string, };

export type FieldsOf = { view: number, };

/**
 * What the panel shows beside the values. It changes with every `view-changed` of the view, with its `docs` and with the
 * settings.
 */
export type FieldsPanel = { 
/**
 * For the grid. Null when no row is active.
 */
target: Target | null, 
/**
 * The name of the param or stay param.
 */
param: string | null, 
/**
 * The search box belongs to this document, also while the selection changes.
 */
doc: DocId | null, reveal: RevealField | null, isStay: boolean, search: string, 
/**
 * Why the search doesn't work. Then every field is shown.
 */
searchError: string | null, 
/**
 * How many fields pass the search.
 */
found: number, total: number, 
/**
 * What to know about the param, such as that the game doesn't read it.
 */
notice: string | null, 
/**
 * The names of the pinned fields.
 */
pins: Array<string>, 
/**
 * How many of the selected rows the game has too, for a reset.
 */
resettable: number, compareField: string | null, version: number, docs: Array<DocId>, };

export type ParamFieldAttributes = { 
/**
 * The storage type, as displayed by ImGui_DisplayPropertyInfo.
 */
kind: string, length: number | null, bits: number | null, range: [string, string] | null, };

export type ParamFieldInformation = { name: string, description: string | null, attributes: ParamFieldAttributes | null, };

/**
 * A field is given by its name.
 */
export type PinChange = { "kind": "Pin", field: string, } | { "kind": "Unpin", field: string, } | { "kind": "Up", field: string, } | { "kind": "Down", field: string, } | { "kind": "Clear" } | { "kind": "ClearAll" };

export type PinFields = { 
/**
 * The name of the param.
 */
param: string, change: PinChange, };

export type ResetFields = { view: number, 
/**
 * The name of the param that the view had when the user chose this.
 */
param: string, path: string, };

export type RevealField = { request: number, path: string, 
/**
 * Only this group has to be expanded to show the field.
 */
group: string | null, };

export type SearchStayFields = { view: number, param?: DocId, text: string, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'param/fields/panel': 'query',
  'param/fields/search-stay': 'edit',
  'param/fields/pin': 'edit',
  'param/fields/reset': 'edit',
  'param/fields/compare': 'edit',
  'param/fields/information': 'query',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'param/fields/panel': { args: FieldsOf; result: FieldsPanel }
    'param/fields/search-stay': { args: SearchStayFields; result: null }
    'param/fields/pin': { args: PinFields; result: null }
    'param/fields/reset': { args: ResetFields; result: Changes | null }
    'param/fields/compare': { args: CompareField; result: null }
    'param/fields/information': { args: DescribeParamField; result: ParamFieldInformation }
  }
}
