// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { ChangedIds, Changes, DocId, Reveal } from '../contract'

/**
 * What to do with cells.
 */
export type CellChange = { "kind": "Move", x: number, y: number, } | { "kind": "Place", rect: CellRect, } | { "kind": "Name", name: string, } | { "kind": "Number", field: CellNumber, value: number, } | { "kind": "Half", half: boolean, };

/**
 * Columns and rows of new cells.
 */
export type CellGrid = { x: number, y: number, columns: number, rows: number, width: number, height: number, spacing: number, 
/**
 * The names are this, a number, and the suffix. Numbers that are taken are left out.
 */
prefix: string, digits: number, suffix: string, start: number, 
/**
 * Leaves out places that other cells are on.
 */
skipOccupied: boolean, };

export type CellImages = { view: number, 
/**
 * An image, or a folder with images.
 */
path: string, };

export type CellInfo = { id: number, name: string, rect: CellRect, 
/**
 * Null when it doesn't say.
 */
half: boolean | null, 
/**
 * The width and height it is shown with, when it has them.
 */
original: [number, number] | null, };

/**
 * One of the numbers of a cell.
 */
export type CellNumber = "x" | "y" | "width" | "height" | "originalWidth" | "originalHeight";

/**
 * A rectangle on a sheet, in pixels.
 */
export type CellRect = { x: number, y: number, width: number, height: number, };

/**
 * What shows the first selected cell of a view.
 */
export type CellUses = { "kind": "None" } | { "kind": "Low" } | { "kind": "NoParams" } | { "kind": "Rows", 
/**
 * Those that show the cell come first.
 */
rows: Array<IconUse>, 
/**
 * The params with icons. The rows can be different when one of them is.
 */
docs: Array<DocId>, };

export type ChangeCells = { view: number, cells: Array<number>, change: CellChange, };

export type DrawCell = { view: number, rect: CellRect, };

/**
 * A row whose field has the number of a cell.
 */
export type IconUse = { param: string, row: number, rowName: string, field: string, 
/**
 * The icon configuration.
 */
group: string, icon: number, 
/**
 * Another cell with the number comes first, and the row shows that one.
 */
instead: ShownInstead | null, 
/**
 * The link to the row.
 */
link: string, };

/**
 * How an import went.
 */
export type ImportReport = { 
/**
 * How many files are in the step. Nothing changed when it is 0.
 */
applied: number, files: number, 
/**
 * One line for each file that failed.
 */
failed: Array<string>, 
/**
 * All of it, for the user.
 */
message: string, };

export type InsertCells = { view: number, files: Array<string>, };

/**
 * Something that is wrong with a layout.
 */
export type IssueInfo = { 
/**
 * The end of the key of its text, `TEXVIEW_Layout_Check_...`.
 */
kind: string, message: string, cells: Array<number>, };

export type LayoutInfo = { file: string, source: LayoutPlace, 
/**
 * Why it can't be edited.
 */
problem: string | null, unsaved: boolean, cells: Array<CellInfo>, 
/**
 * In the order of the cells. The first is the one whose fields are shown.
 */
selected: Array<number>, issues: Array<IssueInfo>, };

/**
 * Where a layout is.
 */
export type LayoutPlace = { "kind": "Binder", path: string, } | { "kind": "Bundled" } | { "kind": "Project" };

/**
 * The layout of the sheet that a view shows. It changes with the selection of the view, and with its documents.
 */
export type LayoutState = { 
/**
 * Null when the view shows no texture.
 */
sheet: SheetInfo | null, layout: LayoutInfo | null, 
/**
 * There is no layout, but one can be made.
 */
canCreate: boolean, 
/**
 * The one of the TPF and the one of the layout, or of the binder that could have it.
 */
docs: Array<DocId>, };

/**
 * The low sheet of the one a view shows.
 */
export type LowSheet = { 
/**
 * Why cells can't be copied to it. Then nothing else is known.
 */
problem: string | null, 
/**
 * The binder with its layout.
 */
path: string, width: number, height: number, cells: number, 
/**
 * Most of its cells are half as large.
 */
half: boolean, 
/**
 * The cells of the high sheet that it doesn't have.
 */
missing: Array<number>, 
/**
 * All of this can be different when one of these is.
 */
docs: Array<DocId>, };

export type OfCellGrid = { view: number, grid: CellGrid, };

/**
 * Cells of the sheet that a view shows.
 */
export type OfLayoutCells = { view: number, cells: Array<number>, };

export type OfTextureView = { view: number, };

export type SheetInfo = { texture: number, name: string, width: number, height: number, };

export type ShownInstead = { name: string, sheet: string, 
/**
 * The path of the binder, or `bundled`.
 */
binder: string, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'texture/layout/state': 'query',
  'texture/layout/uses': 'query',
  'texture/layout/grid': 'query',
  'texture/layout/select': 'edit',
  'texture/layout/create': 'edit',
  'texture/layout/add-next': 'edit',
  'texture/layout/draw': 'edit',
  'texture/layout/generate': 'edit',
  'texture/layout/delete': 'edit',
  'texture/layout/change': 'edit',
  'texture/layout/export': 'task',
  'texture/layout/replace': 'task',
  'texture/layout/replace-folder': 'task',
  'texture/layout/insert': 'task',
  'texture/layout/low': 'task',
  'texture/layout/copy-to-low': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'texture/layout/state': { args: OfTextureView; result: LayoutState }
    'texture/layout/uses': { args: OfTextureView; result: CellUses }
    'texture/layout/grid': { args: OfCellGrid; result: CellGrid }
    'texture/layout/select': { args: OfLayoutCells; result: null }
    'texture/layout/create': { args: OfTextureView; result: Changes | null }
    'texture/layout/add-next': { args: OfTextureView; result: Changes | null }
    'texture/layout/draw': { args: DrawCell; result: Changes | null }
    'texture/layout/generate': { args: OfCellGrid; result: Changes | null }
    'texture/layout/delete': { args: OfTextureView; result: Changes | null }
    'texture/layout/change': { args: ChangeCells; result: Changes | null }
  }
  interface ProjectTasks {
    'texture/layout/export': { args: OfTextureView; result: string }
    'texture/layout/replace': { args: CellImages; result: ImportReport }
    'texture/layout/replace-folder': { args: CellImages; result: ImportReport }
    'texture/layout/insert': { args: InsertCells; result: ImportReport }
    'texture/layout/low': { args: OfTextureView; result: LowSheet | null }
    'texture/layout/copy-to-low': { args: OfLayoutCells; result: ImportReport }
  }
}
