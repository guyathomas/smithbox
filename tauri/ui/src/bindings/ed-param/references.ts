// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { DocId, Use } from '../contract'

export type CopyName = { from: number, to: number, };

export type Distribution = { field: string, 
/**
 * In the order of the values.
 */
values: Array<ValueCount>, version: number, docs: Array<DocId>, };

export type DistributionOf = { view: number, 
/**
 * The internal name, `ID` or `Name`.
 */
field: string, };

export type FileOfField = { row: number, field: string, 
/**
 * Which of those that the metadata has for the field.
 */
file: number, isModded: boolean, };

export type GraphOf = { view: number, };

/**
 * What the row name tool takes a name from.
 */
export type NameSource = "Rows" | "Texts" | "RowTexts" | "Aliases";

export type OfView = { view: number, };

/**
 * One value for each whole number from `start` on.
 */
export type ParamGraph = { row: number, 
/**
 * The titles of the axes. Empty for none.
 */
x: string, y: string, start: number, values: Array<number>, min: number, max: number, 
/**
 * Why there is no curve.
 */
problem: string | null, version: number, docs: Array<DocId>, };

export type SearchValue = { 
/**
 * The name of the param.
 */
param: string, field: string, value: string, };

export type SetColor = { row: number, 
/**
 * The one that the colour is placed at.
 */
field: string, 
/**
 * Red, green and blue, from 0 to 1.
 */
color: [number, number, number], };

/**
 * The two directions of the row name tool, for the selected rows of a view.
 */
export type TakeNames = { view: number, 
/**
 * The internal name.
 */
field: string, 
/**
 * Null: the rows that the field refers to get the names of the selected ones.
 */
from: NameSource | null, 
/**
 * Put between the name that is there and the new one, which is then added to it. Null: it is replaced.
 */
append: string | null, };

export type TextOfRow = { row: number, 
/**
 * The entry of the text.
 */
entry: number, };

export type UsesOfRow = { 
/**
 * The name of the param.
 */
param: string, id: number, };

export type ValueCount = { value: string, count: number, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'param/references/graph': 'query',
  'param/references/distribution': 'query',
  'param/references/text-of-row': 'query',
  'param/references/search': 'edit',
  'param/references/set-color': 'edit',
  'param/references/copy-name': 'edit',
  'param/references/inherit-name': 'edit',
  'param/references/name-from-text': 'edit',
  'param/references/text-from-name': 'edit',
  'param/references/take-names': 'edit',
  'param/references/reveal': 'task',
  'param/references/export-graph': 'task',
  'param/references/uses': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'param/references/graph': { args: GraphOf; result: ParamGraph | null }
    'param/references/distribution': { args: DistributionOf; result: Distribution }
    'param/references/text-of-row': { args: number; result: string | null }
    'param/references/search': { args: SearchValue; result: null }
    'param/references/set-color': { args: SetColor; result: null }
    'param/references/copy-name': { args: CopyName; result: null }
    'param/references/inherit-name': { args: OfView; result: null }
    'param/references/name-from-text': { args: TextOfRow; result: null }
    'param/references/text-from-name': { args: TextOfRow; result: null }
    'param/references/take-names': { args: TakeNames; result: null }
  }
  interface ProjectTasks {
    'param/references/reveal': { args: FileOfField; result: null }
    'param/references/export-graph': { args: GraphOf; result: string | null }
    'param/references/uses': { args: UsesOfRow; result: Array<Use> }
  }
}
