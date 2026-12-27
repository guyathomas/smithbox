// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type AssetRow = { id: string, 
/**
 * Empty if it has none
 */
alias: string, };

export type AssetSearch = { filter: string, exact: boolean, };

export type ModelPreview = { "state": "pending" } | { "state": "ready", number: number, } | { "state": "unavailable", reason: string, };

export type ModelToPreview = { id: string, kind: PreviewKind, 
/**
 * Whose piece it is. Empty for the others.
 */
map?: string | null, };

export type PreviewKind = "Character" | "Asset" | "MapPiece";

export type ShowPreviews = { 
/**
 * What the browser is called. What it showed before counts no more.
 */
browser: string, 
/**
 * What is on the screen or near it. The first are drawn first.
 */
models: Array<ModelToPreview>, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'preview/assets': 'query',
  'preview/models/show': 'task',
  'preview/models/picture': 'query',
  'preview/models/clear': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'preview/assets': { args: AssetSearch; result: Array<AssetRow> }
    'preview/models/picture': { args: ModelToPreview; result: ArrayBuffer }
    'preview/models/clear': { args: null; result: null }
  }
  interface ProjectTasks {
    'preview/models/show': { args: ShowPreviews; result: Array<ModelPreview> }
  }
}
