// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { ChangedIds, Changes, Choice, DocId, Options, Reveal, Widget } from '../contract'

export type AddMissingToGparam = { view: number, 
/**
 * Null for all of them.
 */
ids: Array<string> | null, };

export type CheckGameFiles = { view: number, source: GameFileSource, };

export type CopyGparamAs = { view: number, 
/**
 * The file to copy, as `gparam/files` gives it.
 */
path: string, 
/**
 * Without its extension.
 */
name: string, };

export type DeleteGparamFile = { path: string, };

export type DuplicateGparamTo = { id: string, 
/**
 * Null keeps the times.
 */
time_of_day: string | null, };

/**
 * Copies the selected values.
 */
export type DuplicateGparamValues = { view: number, 
/**
 * Null for the IDs that they have plus the offset of the view, as the shortcut does it.
 */
to: DuplicateGparamTo | null, };

export type GameFileCheck = { 
/**
 * Game-facing name, or the file and its binder ID.
 */
name: string, 
/**
 * File in the game's virtual file system.
 */
path: string, modified: boolean, bytes: number | null, error: string | null, 
/**
 * Inclusive entry IDs of an FMG. An empty one has no range.
 */
range: [number, number] | null, };

export type GameFileChecks = { game: string, 
/**
 * Whether the C# source has a profile for this game.
 */
supported: boolean, files: Array<GameFileCheck>, };

export type GameFileSource = "Selected" | "Container" | "Modified" | "Vanilla";

export type GparamDuplicate = { 
/**
 * The next free ID at the time of the row.
 */
id: number, 
/**
 * As text. Null in a file without one.
 */
timeOfDay: string | null, };

export type GparamDuplicateOffset = { view: number, offset: number, };

/**
 * About the field that a view shows: the information column, how its values are edited, and what Duplicate starts with.
 */
export type GparamFieldInfo = { field: number, 
/**
 * The type of its values, such as `Float`.
 */
typeName: string, description: string, options: Array<GparamOption>, widget: Widget, 
/**
 * For the active row. Null when there is none.
 */
duplicate: GparamDuplicate | null, };

export type GparamFileInfo = { 
/**
 * Its row in the list of files.
 */
row: number, name: string, path: string, 
/**
 * Whether the project has a copy of its own, which can be deleted.
 */
isInProject: boolean, 
/**
 * Whether the game has the file, so that it stays in the list after that.
 */
isInGame: boolean, };

export type GparamOption = { value: string, 
/**
 * Empty when it has none in the language of the annotations.
 */
name: string, };

/**
 * What a view shows. It changes with every `view-changed` of the view, with its `docs` and with the settings.
 */
export type GparamPanel = { file: GparamFileInfo | null, 
/**
 * Null while the file isn't open. Then `gparam/view/open-file` reads it, unless there is an `error`.
 */
doc: DocId | null, error: string | null, group: GparamPlace | null, field: GparamPlace | null, 
/**
 * The selected values of the field, in their order.
 */
rows: Array<number>, active: number | null, hasTimeOfDay: boolean, searches: GparamSearches, 
/**
 * Whether files come in two kinds, loose and in binders, so that a setting says which ones the list has.
 */
hasBinders: boolean, duplicateOffset: number, docs: Array<DocId>, version: number, };

export type GparamPlace = { id: number, key: string, 
/**
 * As the user sees it.
 */
name: string, 
/**
 * How many fields the group has, or how many values the field has.
 */
count: number, };

export type GparamSearches = { files: Search, groups: Search, fields: Search, values: Search, };

/**
 * A group or a field that the annotations know and the file doesn't have.
 */
export type MissingFromGparam = { id: string, name: string, };

export type OfGparamView = { view: number, };

export type OpenGparamViews = { views: Array<number>, active: number, };

export type Search = { text: string, 
/**
 * A term has to be the whole text.
 */
exact: boolean, };

export type SearchInGparamView = { view: number, list: Searched, search: Search, };

export type Searched = "Files" | "Groups" | "Fields" | "Values";

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'gparam/view/open': 'edit',
  'gparam/view/close': 'edit',
  'gparam/view/activate': 'edit',
  'gparam/view/search': 'edit',
  'gparam/view/duplicate-offset': 'edit',
  'gparam/view/open-file': 'task',
  'gparam/file/copy-as': 'task',
  'gparam/file/delete': 'task',
  'gparam/groups/missing': 'query',
  'gparam/fields/missing': 'query',
  'gparam/groups/add': 'edit',
  'gparam/fields/add': 'edit',
  'gparam/groups/delete': 'edit',
  'gparam/fields/delete': 'edit',
  'gparam/values/delete': 'edit',
  'gparam/values/add-first': 'edit',
  'gparam/values/duplicate': 'edit',
  'gparam/reload/check': 'task',
  'gparam/views': 'query',
  'gparam/view': 'query',
  'gparam/files/status-version': 'query',
  'gparam/field/info': 'query',
  'gparam/value/text': 'query',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'gparam/view/open': { args: null; result: number }
    'gparam/view/close': { args: OfGparamView; result: null }
    'gparam/view/activate': { args: OfGparamView; result: null }
    'gparam/view/search': { args: SearchInGparamView; result: null }
    'gparam/view/duplicate-offset': { args: GparamDuplicateOffset; result: null }
    'gparam/groups/missing': { args: OfGparamView; result: Array<MissingFromGparam> }
    'gparam/fields/missing': { args: OfGparamView; result: Array<MissingFromGparam> }
    'gparam/groups/add': { args: AddMissingToGparam; result: Changes | null }
    'gparam/fields/add': { args: AddMissingToGparam; result: Changes | null }
    'gparam/groups/delete': { args: OfGparamView; result: Changes | null }
    'gparam/fields/delete': { args: OfGparamView; result: Changes | null }
    'gparam/values/delete': { args: OfGparamView; result: Changes | null }
    'gparam/values/add-first': { args: OfGparamView; result: Changes | null }
    'gparam/values/duplicate': { args: DuplicateGparamValues; result: Changes | null }
    'gparam/views': { args: null; result: OpenGparamViews }
    'gparam/view': { args: OfGparamView; result: GparamPanel }
    'gparam/files/status-version': { args: null; result: number }
    'gparam/field/info': { args: OfGparamView; result: GparamFieldInfo | null }
    'gparam/value/text': { args: OfGparamView; result: string | null }
  }
  interface ProjectTasks {
    'gparam/view/open-file': { args: OfGparamView; result: null }
    'gparam/file/copy-as': { args: CopyGparamAs; result: string }
    'gparam/file/delete': { args: DeleteGparamFile; result: boolean }
    'gparam/reload/check': { args: CheckGameFiles; result: GameFileChecks }
  }
}
