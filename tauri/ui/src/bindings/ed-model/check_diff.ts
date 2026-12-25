// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { AppError, ChangedIds, Changes, DocId, ErrorCode, FailedFile, Reveal, SaveReport } from '../contract'

/**
 * A field that isn't as in the game.
 */
export type ChangedModelField = { path: string, current: string, vanilla: string, 
/**
 * The vertices and all that belongs to them.
 */
isGeometry: boolean, canRevert: boolean, };

export type CheckedModels = { 
/**
 * The models that were looked at.
 */
models: Array<DocId>, 
/**
 * Errors first, then by model.
 */
problems: Array<ModelProblem>, 
/**
 * Whether one of them stops a save, as the settings say.
 */
stopsSave: boolean, };

/**
 * The model of a view beside that of the game.
 */
export type ComparedModel = { 
/**
 * The model. Null when the view shows none.
 */
name: string | null, 
/**
 * Null until `model/vanilla/read` was called for the model. The rest is empty unless it is true.
 */
hasVanilla: boolean | null, counts: Array<ModelObjectCounts>, modified: Array<ComparedModelObject>, added: Array<ComparedModelObject>, 
/**
 * Those of the game that the model doesn't have.
 */
removed: Array<RemovedModelObject>, 
/**
 * The first selected object that can be compared, or else the model itself with its header.
 */
selected: SelectedModelObject | null, docs: Array<DocId>, };

export type ComparedModelObject = { object: number, kind: ObjectKind, name: string, selected: boolean, };

export type ModelObjectCounts = { kind: ObjectKind, current: number, vanilla: number, modified: number, added: number, removed: number, };

export type ModelProblem = { severity: ModelProblemSeverity, model: DocId, modelName: string, 
/**
 * What to select. Null when it is the model.
 */
object: number | null, objectName: string, text: string, };

/**
 * What problems are about. Null when it is the model.
 */
export type ModelProblemPlace = { model: DocId, object: number | null, };

export type ModelProblemSeverity = "Error" | "Warning" | "Info";

export type ModelProblemViews = { 
/**
 * For each the view where it can be selected. Null when none shows the model, or the object is gone.
 */
views: Array<number | null>, docs: Array<DocId>, };

/**
 * The models to look at: these, or without them those that a save of the view, or without a view of everything, would write
 * because they have changes or the settings say so.
 */
export type ModelsToCheck = { view: number | null, 
/**
 * Closed ones are left out.
 */
models: Array<DocId> | null, };

/**
 * What an object of a model is (`ModelEntityType.cs`).
 */
export type ObjectKind = "clm2" | "hkxpwv" | "edge" | "grass" | "acb" | "collision" | "material" | "node" | "dummy" | "mesh" | "skeletons";

export type OfModel = { model: DocId, };

export type OfModelView = { view: number, };

export type RemovedModelObject = { kind: ObjectKind, 
/**
 * Its index in the model of the game, for `model/vanilla/restore`. A mesh can't be restored alone.
 */
index: number, name: string, };

/**
 * Puts an object of the game that the model doesn't have at the end of its list.
 */
export type RestoreModelObject = { view: number, 
/**
 * Of `removed`.
 */
kind: ObjectKind, index: number, };

/**
 * Sets an object back to what it is in the game, as one step.
 */
export type RevertModelObject = { view: number, 
/**
 * Of `selected`.
 */
object: number, 
/**
 * Only this field. Null for all that can be set back. What can't is in the log then.
 */
path: string | null, };

export type SelectedModelObject = { 
/**
 * For `model/vanilla/revert`.
 */
object: number, 
/**
 * Null for the model.
 */
kind: ObjectKind | null, name: string, 
/**
 * The game doesn't have it.
 */
added: boolean, fields: Array<ChangedModelField>, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'model/check': 'query',
  'model/check/places': 'query',
  'model/save': 'task',
  'model/vanilla/read': 'task',
  'model/vanilla/compare': 'query',
  'model/vanilla/revert': 'edit',
  'model/vanilla/restore': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'model/check': { args: ModelsToCheck; result: CheckedModels }
    'model/check/places': { args: Array<ModelProblemPlace>; result: ModelProblemViews }
    'model/vanilla/compare': { args: OfModelView; result: ComparedModel }
    'model/vanilla/revert': { args: RevertModelObject; result: Changes | null }
    'model/vanilla/restore': { args: RestoreModelObject; result: Changes }
  }
  interface ProjectTasks {
    'model/save': { args: OfModel; result: SaveReport }
    'model/vanilla/read': { args: OfModelView; result: boolean }
  }
}
