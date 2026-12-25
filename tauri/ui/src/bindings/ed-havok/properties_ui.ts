// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { AppError, DocId, ErrorCode, Target } from '../contract'

/**
 * The two editors of Havok files.
 */
export type HavokEditorId = "hkx" | "behavior";

/**
 * What the panel shows beside the fields. It changes with every `view-changed` of the view, with the document, and when files
 * are saved.
 */
export type HavokPropertiesInfo = { 
/**
 * What is edited: the object that is selected, or the whole file. Null without a file, and when nothing is selected in
 * a behavior.
 */
target: Target | null, 
/**
 * The class of the object. Null for an event or a variable.
 */
class: string | null, 
/**
 * The name of the binder and that of the file in it.
 */
binder: string | null, file: string | null, 
/**
 * The path of the file.
 */
path: string | null, isUnsaved: boolean, 
/**
 * Why the file can't be read.
 */
error: AppError | null, 
/**
 * The file that `havok/properties/load` has to read something for: the game's copy, or the animations of the character.
 */
unread: number | null, 
/**
 * As `havok/properties/search` set it.
 */
search: string, exact: boolean, docs: Array<DocId>, };

/**
 * Gives an object a name of the community, by its own name in the file.
 */
export type NameHavokObject = { file: number, object: string, name: string, };

export type OfHavokView = { editor: HavokEditorId, view: number, };

export type SearchHavokProperties = { editor: HavokEditorId, view: number, 
/**
 * For names of fields, or for values after `val:`.
 */
text: string, exact: boolean, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'havok/properties/info': 'query',
  'havok/properties/search': 'edit',
  'havok/properties/load': 'task',
  'havok/properties/name': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'havok/properties/info': { args: OfHavokView; result: HavokPropertiesInfo }
    'havok/properties/search': { args: SearchHavokProperties; result: null }
  }
  interface ProjectTasks {
    'havok/properties/load': { args: OfHavokView; result: null }
    'havok/properties/name': { args: NameHavokObject; result: null }
  }
}
