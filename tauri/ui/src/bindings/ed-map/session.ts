// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { AppError, DocId, ErrorCode, FailedFile, SaveReport } from '../contract'

export type CloseArgs = { view: number, 
/**
 * Null at first. The command then asks if something is unsaved.
 */
answer: UnsavedAnswer | null, };

export type InView = { view: number, };

export type LoadAllArgs = { view: number, maps: Array<string>, 
/**
 * Loaded first and picked at the end. Else the first of them is.
 */
preferred: string | null, };

export type LoadArgs = { view: number, map: string, 
/**
 * Its root becomes the selection, and it becomes the picked map when all loads are over.
 */
select: boolean, 
/**
 * Doesn't wait for the maps that are loading, as for related maps.
 */
atOnce: boolean, };

/**
 * How far the loads of a view are. Empty when nothing is loading.
 */
export type LoadProgress = { done: number, 
/**
 * With those that are done and those that wait.
 */
total: number, loading: Array<string>, queued: Array<string>, };

export type LoadTask = { view: number, map: string, ticket: number, };

/**
 * A map in the map list.
 */
export type MapItem = { 
/**
 * `m10_00_00_00`
 */
name: string, 
/**
 * What the user knows it as. Can be empty.
 */
alias: string, state: MapState, 
/**
 * The view that has it open, or that loads it.
 */
view: number | null, 
/**
 * Null when it isn't open.
 */
open: OpenMapInfo | null, };

export type MapState = "Closed" | "Queued" | "Loading" | "Open" | "OpenElsewhere";

export type MapsArgs = { maps: Array<string>, };

/**
 * A reference to an object that isn't there. The user can clear it or go to the object that has it.
 */
export type MissingName = { object: number, 
/**
 * The paths of the fields that have the name. Empty when it is that of a part's model.
 */
fields: Array<string>, name: string, };

export type OpenMapInfo = { doc: DocId, 
/**
 * The object that everything else in the map is under.
 */
root: number, 
/**
 * The documents of its unsaved files. That of the map itself stands for its MSB.
 */
unsaved: Array<DocId>, saveError: SaveError | null, };

export type PickArgs = { view: number, map: string | null, };

/**
 * Why the last save of a map failed (`MapContainer.SaveError`). It is kept until one works.
 */
export type SaveError = { message: string, missing: MissingName | null, 
/**
 * Another number for each save that the user asked for, which the page tells the user about once. Null after an
 * automatic one, or when the settings say not to.
 */
attempt: number | null, };

export type SelectArgs = { view: number, objects: Array<number>, mode: SelectMode, };

export type SelectMode = "Replace" | "Add" | "Toggle";

export type UnloadArgs = { maps: Array<string>, 
/**
 * Null at first. The command then asks if something is unsaved.
 */
answer: UnsavedAnswer | null, };

export type Unloaded = { "kind": "Done" } | { "kind": "Ask", title: string, text: string, 
/**
 * The maps with unsaved changes. Without any the question is only whether to go on, and either answer does.
 */
unsaved: Array<string>, };

/**
 * What the user wants to happen to the unsaved changes of maps that are closed.
 */
export type UnsavedAnswer = "Save" | "Discard";

export type ViewInfo = { view: number, 
/**
 * The one that links use.
 */
isActive: boolean, 
/**
 * The map that is picked in the list. It needn't be open.
 */
map: string | null, 
/**
 * In the order they were selected.
 */
objects: Array<number>, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'map/maps': 'query',
  'map/load-progress': 'query',
  'map/load': 'edit',
  'map/load-all': 'edit',
  'map/load-file': 'task',
  'map/unload': 'task',
  'map/unload-all': 'task',
  'map/save': 'task',
  'map/views': 'query',
  'map/open-view': 'edit',
  'map/restore-view': 'edit',
  'map/activate-view': 'edit',
  'map/close-view': 'task',
  'map/pick': 'edit',
  'map/select': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'map/maps': { args: InView; result: Array<MapItem> }
    'map/load-progress': { args: InView; result: LoadProgress }
    'map/load': { args: LoadArgs; result: null }
    'map/load-all': { args: LoadAllArgs; result: null }
    'map/views': { args: null; result: Array<ViewInfo> }
    'map/open-view': { args: null; result: number }
    'map/restore-view': { args: null; result: number }
    'map/activate-view': { args: InView; result: null }
    'map/pick': { args: PickArgs; result: null }
    'map/select': { args: SelectArgs; result: null }
  }
  interface ProjectTasks {
    'map/load-file': { args: LoadTask; result: null }
    'map/unload': { args: UnloadArgs; result: Unloaded }
    'map/unload-all': { args: CloseArgs; result: Unloaded }
    'map/save': { args: MapsArgs; result: SaveReport }
    'map/close-view': { args: CloseArgs; result: Unloaded }
  }
}
