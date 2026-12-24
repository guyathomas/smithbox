// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type ApplyGparamData = { view: number, place: GparamTransferPlace, 
/**
 * Of the data that the user sees. Other data can have been loaded since.
 */
id: number, mode: number | null, };

export type CheckGparamData = { view: number, place: GparamTransferPlace, 
/**
 * Of the kind of the data: a value of the setting `GparamEditor_Transfer_*_Mode`, which is taken without one.
 */
mode: number | null, };

export type ExportGparamData = { view: number, kind: GparamTransferKind, 
/**
 * The whole path of the file to write.
 */
path: string, };

export type GparamDataSource = { "kind": "Clipboard" } | { "kind": "File", path: string, };

/**
 * Data that was read and not applied yet, or that is held to apply it to several places.
 */
export type GparamLoaded = { 
/**
 * For the list `gparam/transfer/items`.
 */
id: number, kind: GparamTransferKind, 
/**
 * What it is and where it is from, in several lines.
 */
description: string, 
/**
 * The length of the list. A whole file has its groups in it.
 */
items: number, };

export type GparamLoadedOf = { view: number, place: GparamTransferPlace, };

/**
 * What a payload would do. Nothing is changed for it.
 */
export type GparamTransferCheck = { 
/**
 * Why it can't be applied.
 */
error: string | null, 
/**
 * Something to know that doesn't stop it.
 */
warning: string | null, 
/**
 * What applying it does.
 */
description: string | null, 
/**
 * Asked before everything in a file is replaced.
 */
question: string | null, };

export type GparamTransferKind = "Gparam" | "Group" | "Field" | "Values";

export type GparamTransferPlace = "Paste" | "Tool";

export type LoadGparamData = { view: number, place: GparamTransferPlace, from: GparamDataSource, };

export type SaveGparamData = { view: number, place: GparamTransferPlace, 
/**
 * The whole path of the file to write.
 */
path: string, };

export type TakeGparamData = { view: number, kind: GparamTransferKind, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'gparam/transfer/copy': 'task',
  'gparam/transfer/export': 'task',
  'gparam/transfer/load': 'task',
  'gparam/transfer/loaded': 'query',
  'gparam/transfer/check': 'query',
  'gparam/transfer/apply': 'edit',
  'gparam/transfer/clear': 'edit',
  'gparam/transfer/copy-loaded': 'task',
  'gparam/transfer/save-loaded': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'gparam/transfer/loaded': { args: GparamLoadedOf; result: GparamLoaded | null }
    'gparam/transfer/check': { args: CheckGparamData; result: GparamTransferCheck }
    'gparam/transfer/apply': { args: ApplyGparamData; result: string }
    'gparam/transfer/clear': { args: GparamLoadedOf; result: null }
  }
  interface ProjectTasks {
    'gparam/transfer/copy': { args: TakeGparamData; result: string }
    'gparam/transfer/export': { args: ExportGparamData; result: string }
    'gparam/transfer/load': { args: LoadGparamData; result: GparamLoaded }
    'gparam/transfer/copy-loaded': { args: GparamLoadedOf; result: string }
    'gparam/transfer/save-loaded': { args: SaveGparamData; result: string }
  }
}
