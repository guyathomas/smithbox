// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { ChangedIds, Changes, DocId, Reveal } from '../contract'

export type CompareRow = { view: number, 
/**
 * Null ends the comparison.
 */
row: number | null, };

export type ExportParam = { param: DocId, };

export type ParamsOf = { view: number, };

/**
 * What is shown beside the list of params. It changes with every `view-changed` of the view, with its `docs` and with the
 * settings.
 */
export type ParamsPanel = { 
/**
 * On first open, offer to import the built-in row names in the configured language.
 */
namePrompt?: RowNamePrompt, search: string, 
/**
 * Why the search doesn't work. Then every param is shown.
 */
searchError: string | null, 
/**
 * How many params pass the search.
 */
found: number, total: number, 
/**
 * The game version of the params, such as `1.16.0.1000`.
 */
gameVersion: string | null, 
/**
 * Whether the game's own params are of a newer version.
 */
isOld: boolean, 
/**
 * Those of the project. Only Dark Souls III has them.
 */
stayParams: Array<DocId>, hasFarModels: boolean, 
/**
 * The names of the pinned params that the project has.
 */
pins: Array<string>, 
/**
 * The param or stay param that the view shows.
 */
active: DocId | null, 
/**
 * The occurrence chosen in the main list if the same param is in several categories.
 */
activeCopy?: number, categoryRevision: number, version: number, docs: Array<DocId>, };

export type PinParam = { 
/**
 * The name of the param.
 */
param: string, pinned: boolean, };

export type PinRows = { view: number, change: RowPinChange, };

export type RowInfo = { row: number, id: number, name: string, };

export type RowJump = { label: string, command: string, };

export type RowNamePrompt = { language: string, label: string, };

/**
 * The rows are the selected ones.
 */
export type RowPinChange = "Pin" | "Unpin" | "Clear" | "ClearAll";

export type RowText = "Ids" | "Names" | "IdsAndNames";

export type RowsOf = { view: number, };

/**
 * What is shown beside the list of rows. It changes with every `view-changed` of the view, with its `docs` and with the
 * settings.
 */
export type RowsPanel = { 
/**
 * Null when no param is shown, or a stay param is.
 */
param: DocId | null, paramName: string, 
/**
 * The stay param that is shown instead. It has no rows.
 */
stay: string | null, search: string, 
/**
 * Why the search doesn't work. Then every row is shown.
 */
searchError: string | null, 
/**
 * How many rows pass the search.
 */
found: number, total: number, active: RowInfo | null, selected: number, 
/**
 * Selected rows missing from both the filtered list and the visible pins.
 */
hiddenSelected: number, 
/**
 * How many of the selected rows the game has too, for a reset.
 */
resettable: number, compareRow: RowInfo | null, 
/**
 * The name of the field that the list has a column for.
 */
compareField: string | null, 
/**
 * The IDs of the pinned rows that are there.
 */
pins: Array<number>, 
/**
 * Whether any param has a pinned row.
 */
hasPins: boolean, version: number, docs: Array<DocId>, 
/**
 * Whether the list has only the rows of one table group.
 */
inGroups: boolean, 
/**
 * The ID of that group. Null while none is chosen.
 */
group: number | null, 
/**
 * Whether the list has a column for how likely a row is rolled in its group.
 */
hasChances: boolean, hasEditorLinks: boolean, };

export type SearchParams = { view: number, text: string, };

export type SelectId = { view: number, id: number, };

export type StepRows = { view: number, down: boolean, };

export type TextOfRows = { view: number, text: RowText, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'param/params/panel': 'query',
  'param/params/search': 'edit',
  'param/params/pin': 'edit',
  'param/params/names-answered': 'edit',
  'param/params/export': 'task',
  'param/rows/panel': 'query',
  'param/rows/jumps': 'query',
  'param/rows/text': 'query',
  'param/rows/selected': 'query',
  'param/rows/pin': 'edit',
  'param/rows/select-all': 'edit',
  'param/rows/keep-visible': 'edit',
  'param/rows/select-id': 'edit',
  'param/rows/compare': 'edit',
  'param/rows/step': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'param/params/panel': { args: ParamsOf; result: ParamsPanel }
    'param/params/search': { args: SearchParams; result: null }
    'param/params/pin': { args: PinParam; result: null }
    'param/params/names-answered': { args: null; result: null }
    'param/rows/panel': { args: RowsOf; result: RowsPanel }
    'param/rows/jumps': { args: number; result: Array<RowJump> }
    'param/rows/text': { args: TextOfRows; result: string }
    'param/rows/selected': { args: RowsOf; result: Array<number> }
    'param/rows/pin': { args: PinRows; result: null }
    'param/rows/select-all': { args: RowsOf; result: null }
    'param/rows/keep-visible': { args: RowsOf; result: null }
    'param/rows/select-id': { args: SelectId; result: number | null }
    'param/rows/compare': { args: CompareRow; result: null }
    'param/rows/step': { args: StepRows; result: Changes | null }
  }
  interface ProjectTasks {
    'param/params/export': { args: ExportParam; result: string }
  }
}
