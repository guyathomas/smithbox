// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type Browse = { kind: ModelPreviewKind, map: string | null, filter: string, exact: boolean, };

export type ModelChoice = { 
/**
 * File stem, for a thumbnail, editor or transfer.
 */
id: string, 
/**
 * Model name for an entity inside an MSB.
 */
modelName: string, alias: string, tags: Array<string>, 
/**
 * Shared map folder, when a map uses another map's models.
 */
assetMapId: string | null, };

export type ModelMap = { map: string, alias: string, };

export type ModelPreviewKind = "Character" | "Asset" | "MapPiece";

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'preview/browser/maps': 'query',
  'preview/browser/models': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'preview/browser/maps': { args: null; result: Array<ModelMap> }
  }
  interface ProjectTasks {
    'preview/browser/models': { args: Browse; result: Array<ModelChoice> }
  }
}
