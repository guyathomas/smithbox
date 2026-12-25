// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

/**
 * How an export went.
 */
export type FileExportReport = { folder: string, exported: number, 
/**
 * Those that were there already.
 */
skipped: number, 
/**
 * One line for each that failed.
 */
failed: Array<string>, 
/**
 * All of it in a sentence, which is in the log too.
 */
message: string, };

export type FileExportRequest = { view: number, what: FileExportWhat, 
/**
 * Another file than the one that is shown, for `What::File`.
 */
path: string | null, };

/**
 * What of a view to export.
 */
export type FileExportWhat = "File" | "Files" | "Folder" | "Entry" | "Entries" | "Texture" | "Unpacked";

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'file/export': 'task',
  'file/export/folder': 'task',
} as const

declare module '$lib/api' {
  interface ProjectTasks {
    'file/export': { args: FileExportRequest; result: FileExportReport }
    'file/export/folder': { args: null; result: string }
  }
}
