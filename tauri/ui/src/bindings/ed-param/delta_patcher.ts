// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type ApplyPatch = { preview: number, mode: ImportMode, };

export type ExpandLine = { preview: number, line: number, open: boolean, };

export type ExportParams = "All" | "Selected";

export type ExportPatch = { 
/**
 * Whose param and rows are the selected ones.
 */
view: number, 
/**
 * Of the file, without the extension.
 */
name: string, tag: string, params: ExportParams, rows: ExportRows, 
/**
 * The user knows that there is a patch with this name.
 */
overwrite: boolean, };

/**
 * Which rows of a param go into a patch.
 */
export type ExportRows = "Modified" | "Selected" | "All";

/**
 * What an import has changed.
 */
export type ImportCounts = { params: number, changed: number, added: number, deleted: number, };

export type ImportMode = "Overwrite" | "Conditional";

export type OfPatchFile = { 
/**
 * The id of its row in the list `param/delta/files`.
 */
file: number, };

export type OfPreview = { preview: number, };

/**
 * A patch that is shown before it is written or applied.
 */
export type PatchPreview = { preview: number, name: string, game: string, 
/**
 * Of the params, as a number.
 */
version: string, 
/**
 * How many it has.
 */
params: number, 
/**
 * It is for another game than the project's.
 */
isForeign: boolean, };

/**
 * What the tool shows beside the list.
 */
export type PatchesPanel = { 
/**
 * The row that is selected, if the list has it.
 */
selected: number | null, 
/**
 * How many patches of other games the list leaves out.
 */
hidden: number, };

export type RenamePatch = { file: number, name: string, tag: string, };

export type SwitchLine = { preview: number, 
/**
 * The id of its row in the list `param/delta/preview`. Null for everything.
 */
line: number | null, on: boolean, };

export type WritePatch = { preview: number, 
/**
 * The user knows that there is a patch with this name.
 */
overwrite: boolean, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'param/delta/files/panel': 'query',
  'param/delta/files/read': 'task',
  'param/delta/files/rename': 'task',
  'param/delta/files/delete': 'task',
  'param/delta/folder': 'task',
  'param/delta/preview/export': 'task',
  'param/delta/preview/import': 'task',
  'param/delta/preview/switch': 'edit',
  'param/delta/preview/expand': 'edit',
  'param/delta/preview/close': 'edit',
  'param/delta/export': 'task',
  'param/delta/import': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'param/delta/files/panel': { args: null; result: PatchesPanel }
    'param/delta/preview/switch': { args: SwitchLine; result: number }
    'param/delta/preview/expand': { args: ExpandLine; result: null }
    'param/delta/preview/close': { args: OfPreview; result: null }
  }
  interface ProjectTasks {
    'param/delta/files/read': { args: null; result: null }
    'param/delta/files/rename': { args: RenamePatch; result: null }
    'param/delta/files/delete': { args: OfPatchFile; result: null }
    'param/delta/folder': { args: null; result: string }
    'param/delta/preview/export': { args: ExportPatch; result: PatchPreview }
    'param/delta/preview/import': { args: OfPatchFile; result: PatchPreview }
    'param/delta/export': { args: WritePatch; result: null }
    'param/delta/import': { args: ApplyPatch; result: ImportCounts }
  }
}
