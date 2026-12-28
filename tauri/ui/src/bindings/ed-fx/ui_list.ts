// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { AppError, ChangedIds, Changes, DocId, ErrorCode, FailedFile, Reveal, SaveReport } from '../contract'

export type ChangeFxEffects = { view: number, docs: Array<DocId>, };

/**
 * Gives an effect another id.
 */
export type ChangeFxId = { view: number, doc: DocId, id: number, 
/**
 * Whether the effects that start it start it with the new id. Needs `fx/lookups/scan`.
 */
updatesCallers: boolean, };

export type CheckFxId = { id: number, };

export type CheckGameFiles = { view: number, source: GameFileSource, };

/**
 * A copy of an effect with another id.
 */
export type DuplicateFx = { view: number, 
/**
 * In the list. If the view shows another version of it, that is copied.
 */
doc: DocId, id: number, 
/**
 * The paths of the binders it goes into.
 */
binders: Array<string>, };

/**
 * Writes effects as they are now as files of the game.
 */
export type ExportFx = { view: number, 
/**
 * In the list. If the view shows another version of one, that is written.
 */
docs: Array<DocId>, 
/**
 * A file for one effect, else a folder.
 */
path: string, isFolder: boolean, };

export type FoundFxAction = { effect: number, place: PlaceInFx, 
/**
 * The effect, where the action is, its name, and the value that fits.
 */
label: string, };

export type FoundFxActions = { found: Array<FoundFxAction>, 
/**
 * There are more than were looked for.
 */
isCut: boolean, };

export type FxBinder = { path: string, name: string, };

/**
 * What an id that the user types means.
 */
export type FxIdInfo = { 
/**
 * The name of an effect with the id: `f000620400`.
 */
name: string, 
/**
 * The effect that has it.
 */
doc: DocId | null, alias: string, 
/**
 * Also when it was deleted and the project isn't saved since.
 */
isTaken: boolean, };

/**
 * What the dialog of an import begins with.
 */
export type FxImportInfo = { 
/**
 * The name of the file.
 */
name: string, 
/**
 * That in the name of the file, else that inside; for a new effect the next free one.
 */
id: number, 
/**
 * Whether there is an effect with the id, whose contents the file can replace.
 */
exists: boolean, 
/**
 * The file is from another game.
 */
warning: string | null, 
/**
 * Then it can't be used at all.
 */
isRefused: boolean, 
/**
 * The paths of the binders with the selected effect, as a beginning.
 */
binders: Array<string>, };

/**
 * How many of some effects are in a binder.
 */
export type FxInBinder = { path: string, count: number, };

/**
 * `{ view, text, exact, filter, resource, openAll, toggled }`. The last two say which binders are open when the effects are
 * grouped by them: all or none but for `toggled`.
 */
export type FxListArgs = { view: number, text: string, exact: boolean, filter: FxListFilter, resource: string, openAll: boolean, toggled: Array<number>, };

/**
 * Which effects are listed, beside the search.
 */
export type FxListFilter = "All" | "Modified" | "Added" | "Unsaved" | "Favorites" | "Recent" | "UsesResource" | "Problems";

/**
 * A field of a param row that has the id of an effect.
 */
export type FxParamUse = { effect: number, param: string, row: number, rowName: string, field: string, 
/**
 * Opens the row.
 */
command: string, };

/**
 * A texture or model with the actions that use it.
 */
export type FxResource = { 
/**
 * `texture` or `model`.
 */
kind: string, id: number, 
/**
 * `s88610_a`, or as the binders have it.
 */
name: string, 
/**
 * The file that the game loads. None if no binder has one.
 */
file: string | null, 
/**
 * The paths of the binders with the file.
 */
binders: Array<string>, 
/**
 * Whether one of these has the effect too.
 */
isNear: boolean, 
/**
 * The first action that uses it.
 */
action: number, 
/**
 * The names of the actions, each once.
 */
actions: Array<string>, };

/**
 * An effect in the list, with what its menu has to know.
 */
export type FxRow = { doc: DocId, id: number, name: string, alias: string, hasVersions: boolean, isOpen: boolean, isFavorite: boolean, 
/**
 * Whether one of its versions can be reverted to the game's.
 */
canRevert: boolean, 
/**
 * The same for the one that the view shows, which can also be compared with it.
 */
canCompare: boolean, };

/**
 * What would miss an effect that is deleted or gets another id.
 */
export type FxUses = { doc: DocId, id: number, name: string, alias: string, binders: number, 
/**
 * The names of the effects that start it, but for those that were asked for. Null before `fx/lookups/scan` ran.
 */
startedBy: Array<string> | null, 
/**
 * Null while the params aren't loaded.
 */
params: Array<FxParamUse> | null, 
/**
 * The time acts and maps, as the last scan found them. Null if there was none.
 */
others: Array<string> | null, };

export type FxVersion = { doc: DocId, 
/**
 * The names of the binders that have it.
 */
label: string, };

/**
 * What the panels of a view show of it.
 */
export type FxViewInfo = { 
/**
 * Whether the effects are found. Otherwise `fx/index` has to run, unless `error` says why there are none.
 */
isIndexed: boolean, error: AppError | null, 
/**
 * The number of effects.
 */
count: number, 
/**
 * Of the game's effect files, with the dot.
 */
extension: string, 
/**
 * One of the games up to Bloodborne, whose effects have no project check.
 */
isOlder: boolean, 
/**
 * Whether `fx/lookups/scan` ran.
 */
isScanned: boolean, shown: ShownFx | null, 
/**
 * The selected effects, by rising id.
 */
picked: Array<FxRow>, item: number | null, 
/**
 * Another number when the list has to show where the effect is.
 */
jumps: number, 
/**
 * The row of the shown effect in the list, and that of the binder above it when they are grouped by these.
 */
row: number | null, heading: number | null, };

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

/**
 * Shows an effect in the view, and where in it.
 */
export type GoToFx = { view: number, id: number, place: PlaceInFx | null, };

/**
 * Reads an effect from a file: as a new one, or in place of the contents of one that is there.
 */
export type ImportFx = { view: number, path: string, id: number, 
/**
 * The effect with the id keeps its binders. If the view shows another version of it, that gets the contents.
 */
replaces: boolean, 
/**
 * The paths of those that a new effect goes into.
 */
binders: Array<string>, };

export type NameFx = { ids: Array<number>, };

export type OfFxDocument = { doc: DocId, };

export type OfFxEffect = { doc: DocId, };

export type OfFxEffects = { docs: Array<DocId>, };

export type OfFxView = { view: number, };

/**
 * An import that the next save writes.
 */
export type PendingFxResource = { 
/**
 * `texture`, `model` or `anibnd`.
 */
kind: string, 
/**
 * `s12345_a.tpf`
 */
file: string, 
/**
 * Whether a binder had a file with this name.
 */
replaces: boolean, 
/**
 * The names of the binders that get it.
 */
binders: Array<string>, };

/**
 * A part of an effect by where it is, so that it can be named before the effect is open.
 */
export type PlaceInFx = { "kind": "node", path: string, config: number | null, action: number | null, } | { "kind": "action", index: number, };

export type ReadFxFile = { view: number, path: string, };

export type RemovePendingFx = { kind: string, file: string, };

/**
 * What to look for. An action has to fit all of it.
 */
export type SearchFx = { 
/**
 * The number of a type, or a part of its name. Empty for all.
 */
action: string, 
/**
 * A part of the name of a value that the action stores.
 */
value: string, 
/**
 * Such a value has a number between these.
 */
range: [number, number] | null, 
/**
 * The number of a texture or model that the action uses. 0 for all.
 */
resource: number, onlyChanged: boolean, };

export type SelectFxItem = { view: number, 
/**
 * Null for nothing.
 */
item: number | null, };

export type SelectFxVersion = { view: number, doc: DocId, };

export type SetFxAlias = { doc: DocId, 
/**
 * Empty to take it away.
 */
name: string, };

/**
 * Sets which binders have some effects.
 */
export type SetFxBinders = { view: number, docs: Array<DocId>, 
/**
 * The paths of the binders that get all of them.
 */
all: Array<string>, 
/**
 * Those that keep the ones they have. No other binder has any of them afterwards.
 */
kept: Array<string>, };

/**
 * The effect that the tree and the inspector show.
 */
export type ShownFx = { doc: DocId, id: number, name: string, alias: string, 
/**
 * Another number whenever the effect is another than before.
 */
revision: number, 
/**
 * Why it can't be read.
 */
error: AppError | null, 
/**
 * More than one only in Demon's Souls.
 */
versions: Array<FxVersion>, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'fx/list/shows': 'query',
  'fx/list/filters': 'query',
  'fx/views': 'query',
  'fx/view/open': 'edit',
  'fx/view/close': 'edit',
  'fx/view/activate': 'edit',
  'fx/view/info': 'query',
  'fx/view/select-version': 'edit',
  'fx/view/select-item': 'edit',
  'fx/view/go': 'edit',
  'fx/binders': 'query',
  'fx/effects/id': 'query',
  'fx/effects/names': 'query',
  'fx/effects/free-id': 'query',
  'fx/effects/in-binders': 'query',
  'fx/effects/uses': 'edit',
  'fx/effects/duplicate': 'edit',
  'fx/effects/set-binders': 'edit',
  'fx/effects/delete': 'edit',
  'fx/effects/revert': 'edit',
  'fx/effects/change-id': 'edit',
  'fx/reload/check': 'task',
  'fx/effects/export': 'task',
  'fx/import/read': 'task',
  'fx/import/run': 'task',
  'fx/resources': 'edit',
  'fx/resources/pending': 'query',
  'fx/resources/remove-pending': 'edit',
  'fx/search': 'task',
  'fx/index': 'task',
  'fx/effects/set-alias': 'task',
  'fx/effects/reload': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'fx/list/shows': { args: FxListArgs; result: boolean }
    'fx/list/filters': { args: null; result: Array<FxListFilter> }
    'fx/views': { args: null; result: Array<number> }
    'fx/view/open': { args: null; result: number }
    'fx/view/close': { args: OfFxView; result: null }
    'fx/view/activate': { args: OfFxView; result: null }
    'fx/view/info': { args: OfFxView; result: FxViewInfo }
    'fx/view/select-version': { args: SelectFxVersion; result: null }
    'fx/view/select-item': { args: SelectFxItem; result: null }
    'fx/view/go': { args: GoToFx; result: null }
    'fx/binders': { args: null; result: Array<FxBinder> }
    'fx/effects/id': { args: CheckFxId; result: FxIdInfo }
    'fx/effects/names': { args: NameFx; result: Array<FxIdInfo> }
    'fx/effects/free-id': { args: CheckFxId; result: number }
    'fx/effects/in-binders': { args: OfFxEffects; result: Array<FxInBinder> }
    'fx/effects/uses': { args: OfFxEffects; result: Array<FxUses> }
    'fx/effects/duplicate': { args: DuplicateFx; result: Changes }
    'fx/effects/set-binders': { args: SetFxBinders; result: Changes | null }
    'fx/effects/delete': { args: ChangeFxEffects; result: Changes }
    'fx/effects/revert': { args: ChangeFxEffects; result: Changes | null }
    'fx/effects/change-id': { args: ChangeFxId; result: Changes }
    'fx/resources': { args: OfFxDocument; result: Array<FxResource> }
    'fx/resources/pending': { args: null; result: Array<PendingFxResource> }
    'fx/resources/remove-pending': { args: RemovePendingFx; result: null }
    'fx/effects/reload': { args: OfFxEffect; result: null }
  }
  interface ProjectTasks {
    'fx/reload/check': { args: CheckGameFiles; result: GameFileChecks }
    'fx/effects/export': { args: ExportFx; result: number }
    'fx/import/read': { args: ReadFxFile; result: FxImportInfo }
    'fx/import/run': { args: ImportFx; result: Changes }
    'fx/search': { args: SearchFx; result: FoundFxActions }
    'fx/index': { args: null; result: null }
    'fx/effects/set-alias': { args: SetFxAlias; result: SaveReport }
  }
}
