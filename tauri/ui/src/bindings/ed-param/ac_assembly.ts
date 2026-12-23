// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { AppError, ChangedIds, Changes, DocId, ErrorCode, FailedFile, Reveal, SaveReport } from '../contract'

export type AcDesign = { id: number, 
/**
 * The name of its entry in the binder.
 */
file: string, isCompressed: boolean, assembleVersion: number, 
/**
 * Null when the design has no place for it.
 */
acName: string | null, dataName: string | null, 
/**
 * The slots whose use is known, as far as the design has them.
 */
parts: Array<AcPart>, others: Array<AcOtherSlot>, 
/**
 * The colours of each record, red, green, blue and alpha: six main ones, then four that nobody knows the use of. Empty
 * when the design has no paint.
 */
records: Array<[[number, number, number, number], [number, number, number, number], [number, number, number, number], [number, number, number, number], [number, number, number, number], [number, number, number, number], [number, number, number, number], [number, number, number, number], [number, number, number, number], [number, number, number, number]]>, };

export type AcName = "AcName" | "DataName";

export type AcNewDesign = { 
/**
 * The row has an ID of a design that isn't there, and the new one gets it. Otherwise the user chooses one.
 */
isLinked: boolean, id: string, 
/**
 * Why the design can't have this ID.
 */
problem: string | null, 
/**
 * The design that has the ID already.
 */
existing: string | null, 
/**
 * Null when there is no design at all.
 */
template: AcTemplate | null, };

/**
 * A slot whose use isn't known.
 */
export type AcOtherSlot = { slot: number, 
/**
 * As it is stored.
 */
value: number, };

/**
 * What the tool shows for a view. It changes with its `docs`, with the view, and when the binder is saved.
 */
export type AcPanel = { 
/**
 * Whether `param/ac-assembly/load` has read them.
 */
isLoaded: boolean, isUnsaved: boolean, 
/**
 * The active row, if it is one of `CharaInitParam`.
 */
row: AcRow | null, 
/**
 * For a row whose design isn't there. Null when it has one, and when the row has no field for it.
 */
create: AcNewDesign | null, design: AcDesign | null, 
/**
 * Why the design of the row can't be read.
 */
error: string | null, version: number, docs: Array<DocId>, };

export type AcPanelOf = { view: number, 
/**
 * What the user typed as the ID of a new design. Without it, and for another row, one is suggested.
 */
typed: TypedAcDesignId | null, 
/**
 * The design that a new one is to be a copy of. If there is none with this ID, the first one is.
 */
template: number, };

export type AcPart = { slot: number, name: string, 
/**
 * The param with the parts for this slot.
 */
param: string, 
/**
 * Negative when the slot is empty.
 */
id: number, 
/**
 * The part. Null when the slot is empty or the param has no such row.
 */
row: AcPartRow | null, };

export type AcPartRow = { 
/**
 * Its id in the project.
 */
row: number, name: string, };

export type AcRow = { 
/**
 * Its id in the project.
 */
row: number, id: number, name: string, 
/**
 * The ID of its design.
 */
assemDataId: number | null, };

export type AcTemplate = { id: number, label: string, 
/**
 * Why it can't be read.
 */
error: string | null, };

export type CopyAcRecord = { design: number, record: number, };

export type CreateAcDesign = { 
/**
 * The row that the design is for, by its id in the project.
 */
row: number, 
/**
 * The design to copy. If there is none with this ID, the first one is.
 */
template: number, id: string, };

export type FillAcDesign = { design: number, 
/**
 * By its id in the project.
 */
row: number, };

export type LinkAcDesign = { 
/**
 * By its id in the project.
 */
row: number, id: string, };

export type RenameAcDesign = { design: number, name: AcName, text: string, };

export type SetAcColor = { design: number, record: number, 
/**
 * Its place in the record.
 */
color: number, 
/**
 * Red, green, blue and alpha.
 */
value: [number, number, number, number], 
/**
 * While it is picked.
 */
live: boolean, };

export type SetAcPart = { design: number, slot: number, 
/**
 * The ID of the part, negative for none. For a slot whose use isn't known, the number to store.
 */
value: string, };

export type TypedAcDesignId = { 
/**
 * The row it was typed for, by its id in the project.
 */
row: number, id: string, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'param/ac-assembly/load': 'task',
  'param/ac-assembly/save': 'task',
  'param/ac-assembly/available': 'query',
  'param/ac-assembly/panel': 'query',
  'param/ac-assembly/create': 'edit',
  'param/ac-assembly/link': 'edit',
  'param/ac-assembly/rename': 'edit',
  'param/ac-assembly/part': 'edit',
  'param/ac-assembly/fill': 'edit',
  'param/ac-assembly/color': 'edit',
  'param/ac-assembly/copy-record': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'param/ac-assembly/available': { args: null; result: boolean }
    'param/ac-assembly/panel': { args: AcPanelOf; result: AcPanel }
    'param/ac-assembly/create': { args: CreateAcDesign; result: Changes }
    'param/ac-assembly/link': { args: LinkAcDesign; result: Changes | null }
    'param/ac-assembly/rename': { args: RenameAcDesign; result: Changes | null }
    'param/ac-assembly/part': { args: SetAcPart; result: Changes | null }
    'param/ac-assembly/fill': { args: FillAcDesign; result: Changes | null }
    'param/ac-assembly/color': { args: SetAcColor; result: Changes | null }
    'param/ac-assembly/copy-record': { args: CopyAcRecord; result: Changes | null }
  }
  interface ProjectTasks {
    'param/ac-assembly/load': { args: null; result: null }
    'param/ac-assembly/save': { args: null; result: SaveReport }
  }
}
