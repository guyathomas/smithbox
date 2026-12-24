// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { DocId } from '../contract'

export type AddTextures = { view: number, tpf: number, 
/**
 * The new ones come after this texture and get its format. Null takes the first one of the TPF.
 */
after: number | null, files: Array<string>, };

/**
 * What to export. A container has to be open.
 */
export type ExportWhat = { "kind": "Texture", texture: number, } | { "kind": "Viewed", texture: number, overwrite: boolean, } | { "kind": "Tpf", tpf: number, } | { "kind": "TpfTextures", tpf: number, } | { "kind": "ContainerTpfs", doc: DocId, } | { "kind": "ContainerTextures", doc: DocId, };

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

export type ReplaceFromFolder = { view: number, tpf: number, folder: string, };

export type ReplaceTexture = { view: number, texture: number, 
/**
 * An image on the user's disk.
 */
file: string, };

/**
 * How an export went.
 */
export type TextureExportReport = { 
/**
 * The files that were written.
 */
files: Array<string>, 
/**
 * One line for each that failed.
 */
failed: Array<string>, 
/**
 * The question whether to write over a file that is there. Nothing was written then.
 */
exists: string | null, };

export type TextureExportRequest = { what: ExportWhat, 
/**
 * Null takes that of the settings.
 */
folder: string | null, 
/**
 * Null takes that of the settings.
 */
format: TextureExportType | null, };

export type TextureExportType = number;

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'texture/import/replace': 'task',
  'texture/import/add': 'task',
  'texture/import/replace-folder': 'task',
  'texture/export': 'task',
} as const

declare module '$lib/api' {
  interface ProjectTasks {
    'texture/import/replace': { args: ReplaceTexture; result: ImportReport }
    'texture/import/add': { args: AddTextures; result: ImportReport }
    'texture/import/replace-folder': { args: ReplaceFromFolder; result: ImportReport }
    'texture/export': { args: TextureExportRequest; result: TextureExportReport }
  }
}
