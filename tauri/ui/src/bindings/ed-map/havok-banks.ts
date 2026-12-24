// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { ChangedIds, Changes, DocId, Reveal } from '../contract'

/**
 * The files of a map (`MapFileType`), in the order they are saved.
 */
export type FileKind = "BTL" | "AIP" | "MPW" | "FVB" | "MSLD" | "BTAB" | "BTPB" | "ACB" | "NVA" | "NVVA" | "Collision" | "Navmesh" | "NVC" | "MFR" | "Wall" | "Edge" | "MSB";

export type FilesOf = { map: DocId, 
/**
 * `Collision` or `Navmesh`.
 */
kind: FileKind, };

/**
 * A row of the files of a map.
 */
export type HavokFileItem = { name: string, state: HavokFileState, isUnsaved: boolean, 
/**
 * The game's own binder doesn't have it.
 */
isAdded: boolean, };

export type HavokFileState = "Unread" | "Read" | "Broken";

/**
 * What [`remove_collisions`] did.
 */
export type Removal = { removed: Array<string>, 
/**
 * The last file of its binder, which stays: new collision is made like it.
 */
kept: Array<string>, 
/**
 * Null when nothing was removed.
 */
changes: Changes | null, };

export type RemoveCollisions = { map: DocId, names: Array<string>, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'map/havok/files': 'query',
  'map/collision/remove': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'map/havok/files': { args: FilesOf; result: Array<HavokFileItem> }
  }
  interface ProjectTasks {
    'map/collision/remove': { args: RemoveCollisions; result: Removal }
  }
}
