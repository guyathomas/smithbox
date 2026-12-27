// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { AppError, ErrorCode, FailedFile, SaveReport } from '../contract'

export type AddMapAiThreads = { view: number, mission: string, };

export type AddMapEntry = { view: number, 
/**
 * Of the list.
 */
path: string, entry: string, 
/**
 * Without looking for its hash.
 */
blank: boolean, };

export type AddMapPartTokens = { view: number, map: string, };

export type CopyMapEntryList = { view: number, path: string, name: string, };

export type DeleteMapEntry = { view: number, path: string, entry: number, };

export type EditMapAiThreads = { view: number, path: string, edit: MapAiThreadsEdit, };

export type EditMapLoadList = { view: number, path: string, edit: MapLoadListEdit, };

export type EditMapPartTokens = { view: number, 
/**
 * Whose list.
 */
map: string, edit: MapPartTokensEdit, };

/**
 * Rows are counted from 0.
 */
export type MapAiThreadsEdit = { "kind": "AddMap", map: string, block: number, } | { "kind": "RemoveMap", map: string, } | { "kind": "Generate" } | { "kind": "ShareOut" } | { "kind": "Index", row: number, index: number, } | { "kind": "Slot", row: number, of: MapAiThreadsSlots, slot: number, };

/**
 * Files of the game leave some enemies out and have some rows too many as well.
 */
export type MapAiThreadsEnemies = { count: number, 
/**
 * Enemies without a row.
 */
missing: number, 
/**
 * Rows for an enemy after the last one.
 */
past: number, };

export type MapAiThreadsMap = { map: string, alias: string, block: number, rows: number, 
/**
 * Null while the map isn't loaded.
 */
enemies: MapAiThreadsEnemies | null, };

/**
 * How many workers there are.
 */
export type MapAiThreadsSlots = "Five" | "Six" | "Twelve";

export type MapAiThreadsState = { mission: number, path: string, 
/**
 * Whether any file has changes.
 */
unsaved: boolean, 
/**
 * Why this one couldn't be read.
 */
error: string | null, rows: number, maps: Array<MapAiThreadsMap>, };

export type MapBlockOf = { map: string, };

export type MapEntryListState = { path: string, name: string, unsaved: boolean, 
/**
 * Why it couldn't be read.
 */
error: string | null, 
/**
 * Null until it is open.
 */
count: number | null, map: string | null, alias: string, 
/**
 * What is known about whose list it is.
 */
owner: Array<string>, 
/**
 * The object, when its map is loaded.
 */
object: number | null, };

export type MapListFile = { kind: MapListFileKind, 
/**
 * Without it all of the kind.
 */
path: string | null, };

export type MapListFileKind = "LoadLists" | "EntryLists" | "PartTokens" | "AiThreads";

export type MapListFilesOfKind = { kind: MapListFileKind, };

/**
 * Lines are counted from 0.
 */
export type MapLoadListEdit = { "kind": "Enable", line: number, enabled: boolean, } | { "kind": "Path", line: number, text: string, } | { "kind": "Comment", line: number, text: string, } | { "kind": "Insert", at: number | null, what: NewMapLoadListLine, } | { "kind": "Duplicate", line: number, } | { "kind": "Move", line: number, down: boolean, } | { "kind": "Delete", line: number, } | { "kind": "Text", text: string, };

export type MapLoadListFile = { path: string, unsaved: boolean, 
/**
 * Why it couldn't be read.
 */
error: string | null, };

export type MapPartTokenEnemies = { count: number, same: boolean, };

/**
 * Entries are counted from 0.
 */
export type MapPartTokensEdit = { "kind": "Remove" } | { "kind": "FromMap" } | { "kind": "Set", entry: number, id: number, } | { "kind": "Insert", at: number | null, } | { "kind": "Duplicate", entry: number, } | { "kind": "Move", entry: number, down: boolean, } | { "kind": "Delete", entry: number, };

export type MapPartTokensOfMap = { map: string, alias: string, count: number, 
/**
 * Whether the project has the map. The game doesn't use a list without one.
 */
hasMap: boolean, 
/**
 * How many enemies of the loaded map have an ID, and whether they are those of the list. Null while it isn't loaded.
 */
enemies: MapPartTokenEnemies | null, };

export type MapPartTokensState = { path: string, unsaved: boolean, 
/**
 * Why the binder couldn't be read.
 */
error: string | null, list: MapPartTokensOfMap | null, };

export type MapQueryOfView = { view: number, };

export type NewMapLoadListLine = "Entry" | "Comment" | "Blank";

export type OfMapLoadList = { path: string, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'map/list-files/kinds': 'query',
  'map/list-files/open': 'task',
  'map/list-files/save': 'task',
  'map/list-files/revert': 'edit',
  'map/load-lists/files': 'query',
  'map/load-lists/text': 'query',
  'map/load-lists/edit': 'edit',
  'map/entry-lists/state': 'query',
  'map/entry-lists/copy': 'edit',
  'map/entry-lists/add': 'task',
  'map/entry-lists/delete': 'edit',
  'map/part-tokens/state': 'query',
  'map/part-tokens/add': 'edit',
  'map/part-tokens/edit': 'edit',
  'map/ai-threads/state': 'query',
  'map/ai-threads/block': 'query',
  'map/ai-threads/add': 'edit',
  'map/ai-threads/edit': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'map/list-files/kinds': { args: null; result: Array<MapListFileKind> }
    'map/list-files/revert': { args: MapListFile; result: null }
    'map/load-lists/files': { args: null; result: Array<MapLoadListFile> }
    'map/load-lists/text': { args: OfMapLoadList; result: string }
    'map/load-lists/edit': { args: EditMapLoadList; result: null }
    'map/entry-lists/state': { args: MapQueryOfView; result: MapEntryListState | null }
    'map/entry-lists/copy': { args: CopyMapEntryList; result: null }
    'map/entry-lists/delete': { args: DeleteMapEntry; result: null }
    'map/part-tokens/state': { args: MapQueryOfView; result: MapPartTokensState | null }
    'map/part-tokens/add': { args: AddMapPartTokens; result: string }
    'map/part-tokens/edit': { args: EditMapPartTokens; result: null }
    'map/ai-threads/state': { args: MapQueryOfView; result: MapAiThreadsState | null }
    'map/ai-threads/block': { args: MapBlockOf; result: number | null }
    'map/ai-threads/add': { args: AddMapAiThreads; result: null }
    'map/ai-threads/edit': { args: EditMapAiThreads; result: null }
  }
  interface ProjectTasks {
    'map/list-files/open': { args: MapListFile; result: null }
    'map/list-files/save': { args: MapListFilesOfKind; result: SaveReport }
    'map/entry-lists/add': { args: AddMapEntry; result: string }
  }
}
