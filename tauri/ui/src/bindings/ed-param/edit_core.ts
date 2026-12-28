// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { ChangedIds, Changes, DocId, Reveal } from '../contract'

/**
 * A new row with the values that the paramdef gives for one.
 */
export type AddRow = { view: number, 
/**
 * Null for the next free one after the active row. One that is taken moves to the next free one too.
 */
id: string | null, };

/**
 * For the paste menu. The IDs after a paste are these plus the offset.
 */
export type ClipboardInfo = { param: DocId, name: string, count: number, minId: number, maxId: number, };

/**
 * Null ends the comparison.
 */
export type Compare = { view: number, row: number | null, 
/**
 * Its index in the paramdef.
 */
field: number | null, };

/**
 * What Copy did.
 */
export type Copied = { count: number, 
/**
 * For the clipboard of the system, where the page puts it: a line for each row, as the setting for it says.
 */
text: string, };

/**
 * For the Duplicate menu. The page sets what the user picks in the settings.
 */
export type DuplicateOptions = { fields: Array<ReferenceField>, 
/**
 * Params that the rows can be copied into.
 */
targets: Array<DuplicateTarget>, };

export type DuplicateTarget = { param: DocId, name: string, };

export type DuplicateTo = { target: DocId, view: number, rows: Array<number> | null, };

export type MoveRows = { 
/**
 * They go before this row, or behind it.
 */
target: number, after: boolean, view: number, rows: Array<number> | null, };

export type OfParam = { param: DocId, };

/**
 * The rows an edit is for: these, or without them those that the view has selected.
 */
export type OfRows = { view: number, rows: Array<number> | null, };

export type OfView = { view: number, };

export type PastePlace = { "kind": "Offset", offset: string, } | { "kind": "AfterSelection" };

export type PasteRows = { view: number, place: PastePlace, 
/**
 * Whether the new rows are selected then.
 */
select: boolean, };

/**
 * A field that a duplicate can move, and by which kinds: `Attack`, `Bullet`, `Behavior`, `SpEffect`, `Source`.
 */
export type ReferenceField = { field: string, kinds: Array<string>, };

export type RenameRows = { name: string, 
/**
 * When the Edit dialog changed both values, apply and undo them together.
 */
id?: string, view: number, rows: Array<number> | null, };

/**
 * What a reset does, for the question before it.
 */
export type ResetCounts = { changed: number, removed: number, restored: number, };

/**
 * Null leaves a search as it is.
 */
export type Search = { view: number, 
/**
 * The param displayed when the user typed. Omit for commands aimed at the current selection.
 */
param?: DocId, rows: string | null, fields: string | null, };

export type SelectMode = "Replace" | "Add" | "Toggle";

export type SelectParam = { view: number, 
/**
 * A param or a stay param of the project.
 */
param: DocId, };

export type SelectRows = { view: number, 
/**
 * Rows that are gone are left out.
 */
rows: Array<number>, mode: SelectMode, 
/**
 * The one that was clicked. When several rows replace the selection, the active row stays if it is one of them.
 */
active: number | null, };

export type SetRowId = { 
/**
 * As it was typed.
 */
id: string, view: number, rows: Array<number> | null, };

export type ShownStay = { doc: DocId, name: string, 
/**
 * Its one object, for the property grid.
 */
object: number, };

/**
 * An open view.
 */
export type ViewInfo = { view: number, 
/**
 * The one that links use.
 */
active: boolean, 
/**
 * The name of the param or stay param it shows.
 */
shown: string | null, };

/**
 * What a view shows. It changes with every `view-changed` of the view, and with its `docs`.
 */
export type ViewState = { view: number, param: DocId | null, 
/**
 * Its name.
 */
paramName: string | null, 
/**
 * Dark Souls III: a stay param that is shown in place of the rows.
 */
stay: ShownStay | null, 
/**
 * The row whose fields are shown.
 */
activeRow: number | null, selectedCount: number, compareRow: number | null, compareField: number | null, rowSearch: string, fieldSearch: string, canGoBack: boolean, version: number, docs: Array<DocId>, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'param/views': 'query',
  'param/view/state': 'query',
  'param/view/open': 'edit',
  'param/view/close': 'edit',
  'param/view/activate': 'edit',
  'param/view/select-param': 'edit',
  'param/view/select-rows': 'edit',
  'param/view/search': 'edit',
  'param/view/compare': 'edit',
  'param/view/back': 'edit',
  'param/row/add': 'edit',
  'param/row/duplicate': 'edit',
  'param/row/duplicate-to': 'edit',
  'param/row/duplicate-options': 'query',
  'param/row/delete': 'edit',
  'param/row/copy': 'edit',
  'param/clipboard': 'query',
  'param/row/paste': 'edit',
  'param/row/move': 'edit',
  'param/row/sort': 'edit',
  'param/row/rename': 'edit',
  'param/row/set-id': 'edit',
  'param/row/reset': 'edit',
  'param/reset-preview': 'query',
  'param/reset': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'param/views': { args: null; result: Array<ViewInfo> }
    'param/view/state': { args: OfView; result: ViewState }
    'param/view/open': { args: null; result: number }
    'param/view/close': { args: OfView; result: null }
    'param/view/activate': { args: OfView; result: null }
    'param/view/select-param': { args: SelectParam; result: null }
    'param/view/select-rows': { args: SelectRows; result: null }
    'param/view/search': { args: Search; result: null }
    'param/view/compare': { args: Compare; result: null }
    'param/view/back': { args: OfView; result: null }
    'param/row/add': { args: AddRow; result: Changes | null }
    'param/row/duplicate': { args: OfRows; result: Changes | null }
    'param/row/duplicate-to': { args: DuplicateTo; result: Changes | null }
    'param/row/duplicate-options': { args: OfView; result: DuplicateOptions }
    'param/row/delete': { args: OfRows; result: Changes | null }
    'param/row/copy': { args: OfRows; result: Copied | null }
    'param/clipboard': { args: null; result: ClipboardInfo | null }
    'param/row/paste': { args: PasteRows; result: Changes | null }
    'param/row/move': { args: MoveRows; result: Changes | null }
    'param/row/sort': { args: OfView; result: Changes | null }
    'param/row/rename': { args: RenameRows; result: Changes | null }
    'param/row/set-id': { args: SetRowId; result: Changes | null }
    'param/row/reset': { args: OfRows; result: Changes | null }
    'param/reset-preview': { args: OfParam; result: ResetCounts | null }
    'param/reset': { args: OfParam; result: Changes | null }
  }
}
