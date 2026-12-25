// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { AppError, DocId, ErrorCode } from '../contract'

/**
 * What the lists of Havok files are divided into (`HavokCategoryMode`). The spellings are in commands and in the names of
 * alias files.
 */
export type Category = "Animation" | "Behavior" | "Character" | "Map_Collision" | "Asset_Collision" | "Navmesh" | "Cutscene" | "Part_Collidable" | "Rumble";

/**
 * Changes the list of the binder that a view shows. The answer is how many files were changed or added.
 */
export type ChangeHavokFiles = { editor: HavokEditorId, view: number, edit: HavokFileEdit, };

/**
 * The category of a view of the Havok Editor. The Behavior Editor has one.
 */
export type ChooseHavokCategory = { view: number, category: Category, };

/**
 * Writes the selected files as they are now into a folder. The answer is their number.
 */
export type ExportHavokFiles = { editor: HavokEditorId, view: number, folder: string, };

export type HavokBehaviorsIndexed = { done: number, total: number, };

export type HavokBinderInfo = { path: string, name: string, 
/**
 * Its row in `havok/binders`.
 */
row: number, 
/**
 * The document of its list of files. Null until it is read.
 */
doc: DocId | null, 
/**
 * A file of its own. Nothing can be added to it or taken from it.
 */
isLoose: boolean, };

/**
 * The two editors of Havok files.
 */
export type HavokEditorId = "hkx" | "behavior";

/**
 * Without a file it is for all that are selected.
 */
export type HavokFileEdit = { "kind": "paste" } | { "kind": "delete" } | { "kind": "rename", path: string, name: string, } | { "kind": "insert", paths: Array<string>, } | { "kind": "compress" } | { "kind": "recompress", compression: string, };

export type HavokFileInfo = { file: number, 
/**
 * In the list of the editor.
 */
row: number, 
/**
 * Without its folder and extension.
 */
name: string, path: string, 
/**
 * Null until it is read.
 */
doc: DocId | null, isBehavior: boolean, };

/**
 * Which file of a binder.
 */
export type HavokLinkTo = { "kind": "file", file: number, } | { "kind": "path", path: string, } | { "kind": "graph", character: string, } | { "kind": "name", name: string, };

/**
 * What the panels of a view show of it. It changes with every `view-changed` of the view, with the files in the binder and
 * when files are saved.
 */
export type HavokViewInfo = { category: Category | null, binder: HavokBinderInfo | null, file: HavokFileInfo | null, picked: Array<number>, 
/**
 * How many of these are compressed.
 */
compressed: number, 
/**
 * How many files the binder has that aren't listed.
 */
hidden: number, error: AppError | null, 
/**
 * The page has to start `havok/view/show` with this.
 */
asked: ShowHavok | null, canPaste: boolean, jumps: number, 
/**
 * Whether `havok/files/compare` has something to do for the colours of the files.
 */
needsStatuses: boolean, 
/**
 * How files can be compressed.
 */
compressions: Array<string>, 
/**
 * How many binders with behaviors are known. Only in the Behavior Editor.
 */
index: HavokBehaviorsIndexed | null, };

export type OfHavokEditor = { editor: HavokEditorId, };

export type OfHavokView = { editor: HavokEditorId, view: number, };

/**
 * Opens or closes a row of the outline.
 */
export type OpenHavokNode = { editor: HavokEditorId, view: number, row: number, open: boolean, };

/**
 * The object that is selected in the outline. Null for none, which stands for the whole file, as the root does.
 */
export type SelectedHavokNode = { doc: DocId, 
/**
 * Null when the outline has no row for it yet.
 */
row: number | null, 
/**
 * The id of the object. Null when it is a part of another one.
 */
object: number | null, };

/**
 * Shows a binder in a view, and a file of it.
 */
export type ShowHavok = { editor: HavokEditorId, view: number, category: Category, binder: string, file: HavokLinkTo | null, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'havok/views': 'query',
  'havok/view/open': 'edit',
  'havok/view/close': 'edit',
  'havok/view/activate': 'edit',
  'havok/view/category': 'edit',
  'havok/view/info': 'query',
  'havok/view/show': 'task',
  'havok/files/compare': 'task',
  'havok/behavior-files/index': 'task',
  'havok/files/copy': 'edit',
  'havok/files/change': 'task',
  'havok/files/export': 'task',
  'havok/outline/open': 'edit',
  'havok/outline/selected': 'query',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'havok/views': { args: OfHavokEditor; result: Array<number> }
    'havok/view/open': { args: OfHavokEditor; result: number }
    'havok/view/close': { args: OfHavokView; result: null }
    'havok/view/activate': { args: OfHavokView; result: null }
    'havok/view/category': { args: ChooseHavokCategory; result: null }
    'havok/view/info': { args: OfHavokView; result: HavokViewInfo }
    'havok/files/copy': { args: OfHavokView; result: null }
    'havok/outline/open': { args: OpenHavokNode; result: null }
    'havok/outline/selected': { args: OfHavokView; result: SelectedHavokNode | null }
  }
  interface ProjectTasks {
    'havok/view/show': { args: ShowHavok; result: null }
    'havok/files/compare': { args: OfHavokView; result: null }
    'havok/behavior-files/index': { args: null; result: null }
    'havok/files/change': { args: ChangeHavokFiles; result: number }
    'havok/files/export': { args: ExportHavokFiles; result: number }
  }
}
