// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { AppError, DocId, ErrorCode, FailedFile, SaveReport } from '../contract'

/**
 * Lists the models of a file in a view, and loads one of them. The answer is null when it loads none.
 */
export type ChooseModel = { view: number, file: number, load: WantedModel, request?: number, };

/**
 * The model of a view, for its menu.
 */
export type ContentsInfo = { name: string, 
/**
 * Of its file, as the project has it.
 */
path: string, hasCollision: boolean, 
/**
 * Whether reading it again would lose something.
 */
hasChanges: boolean, 
/**
 * The settings show how it differs from the game's, and `model/vanilla/read` wasn't called for it yet.
 */
needsVanilla: boolean, jump?: ModelJump, };

/**
 * Opens or closes a row of the contents of a view.
 */
export type FoldContents = { view: number, row: number, open: boolean, };

export type ModelFileInfo = { id: number, name: string, path: string, 
/**
 * The first list that has it.
 */
list: ModelList | null, };

/**
 * GotoTreeTarget for a model link. Following the same link twice requests a second scroll.
 */
export type ModelJump = { request: number, object: number, };

/**
 * The lists of files with models. A file is in the first one that has it.
 */
export type ModelList = "mapPieces" | "characters" | "assets" | "parts" | "collisions";

export type OfModelList = { list: ModelList, };

export type OfModelView = { view: number, };

/**
 * Gives a file a name in the project's aliases, and saves them. An empty one takes it away.
 */
export type SetModelAlias = { list: ModelList, file: number, name: string, };

/**
 * Shows or hides objects in the viewport. The file doesn't have this.
 */
export type SetModelVisible = { view: number, 
/**
 * Null for all.
 */
object: number | null, 
/**
 * All of the kind of the object.
 */
sameKind: boolean, visible: boolean, };

/**
 * How far `model/index-sidecars` is with a list. There is no event for it.
 */
export type SidecarProgress = { done: number, total: number, finished: boolean, 
/**
 * Another number once the list can have more rows.
 */
version: number, };

/**
 * The file that a view lists the models of. It changes with every `view-changed` of the view, and when files are saved.
 */
export type ViewedFile = { file: ModelFileInfo | null, 
/**
 * Null until they are read, and when they can't be.
 */
models: Array<string> | null, 
/**
 * Why they can't be read.
 */
error: string | null, 
/**
 * What a click or a link wants the view to choose: the page starts the task for it.
 */
asked: ChooseModel | null, 
/**
 * Whether the game has assets. Older ones have objects in their place.
 */
hasAssets: boolean, };

/**
 * Which model of a file to load.
 */
export type WantedModel = { "kind": "none" } | { "kind": "first" } | { "kind": "named", name: string, 
/**
 * The first one when there is none with the name.
 */
orFirst: boolean, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'model/view/file': 'query',
  'model/view/choose': 'task',
  'model/files/index': 'query',
  'model/files/set-alias': 'task',
  'model/contents/info': 'query',
  'model/contents/fold': 'edit',
  'model/contents/set-visible': 'edit',
  'model/contents/reveal': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'model/view/file': { args: OfModelView; result: ViewedFile }
    'model/files/index': { args: OfModelList; result: SidecarProgress | null }
    'model/contents/info': { args: OfModelView; result: ContentsInfo | null }
    'model/contents/fold': { args: FoldContents; result: null }
    'model/contents/set-visible': { args: SetModelVisible; result: null }
    'model/contents/reveal': { args: OfModelView; result: number | null }
  }
  interface ProjectTasks {
    'model/view/choose': { args: ChooseModel; result: DocId | null }
    'model/files/set-alias': { args: SetModelAlias; result: SaveReport }
  }
}
