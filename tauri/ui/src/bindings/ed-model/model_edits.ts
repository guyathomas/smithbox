// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { ChangedIds, Changes, DocId, Reveal } from '../contract'

/**
 * With one dummy selected, the new one goes to its group and place. Otherwise it follows the one bone that is selected.
 */
export type AddDummy = { view: number, 
/**
 * Where it goes without either, in the space of the viewport.
 */
point: [number, number, number] | null, };

/**
 * Shows a model in a view. The answer is null when the view was told to show another one meanwhile.
 */
export type LoadModel = { view: number, file: number, name: string, };

export type LoadingModel = { file: number, name: string, };

/**
 * The lists of files with models. A file is in the first one that has it.
 */
export type ModelList = "mapPieces" | "characters" | "assets" | "parts" | "collisions";

/**
 * `TreeObjectOrderMovementType`
 */
export type ModelObjectMove = "up" | "down" | "top" | "bottom";

/**
 * An open view.
 */
export type ModelViewInfo = { view: number, 
/**
 * The one that links use.
 */
active: boolean, 
/**
 * The model it shows or loads.
 */
shown: string | null, };

/**
 * What a view shows. It changes with every `view-changed` of the view, and with its `docs`.
 */
export type ModelViewState = { view: number, model: ShownModel | null, loading: LoadingModel | null, 
/**
 * In the order they were selected.
 */
selection: Array<number>, 
/**
 * What the only selected object is called.
 */
selectedName: string | null, rootSelected: boolean, canPull: boolean, 
/**
 * The models it showed before that keep their history, the last one at the end.
 */
parked: Array<ParkedModel>, version: number, docs: Array<DocId>, };

export type MoveModelObject = { to: ModelObjectMove, view: number, objects: Array<number> | null, };

export type OfModel = { model: DocId, };

/**
 * A file with models, by its id.
 */
export type OfModelFile = { file: number, };

export type OfModelList = { list: ModelList, };

/**
 * The objects that an edit is for: these, or without them those that the view has selected.
 */
export type OfModelObjects = { view: number, objects: Array<number> | null, };

export type OfModelView = { view: number, };

export type ParkedModel = { 
/**
 * Its undo and redo steps.
 */
steps: number, model: DocId, file: number, name: string, unsaved: boolean, };

/**
 * Moves objects together so that their middle is at the point, in the space of the viewport.
 */
export type PullModelObjects = { point: [number, number, number], view: number, objects: Array<number> | null, };

export type SelectMode = "Replace" | "Add" | "Toggle";

export type SelectModelObjects = { view: number, 
/**
 * Objects that are gone are left out.
 */
objects: Array<number>, mode: SelectMode, };

/**
 * Gives a bone or dummy another parent bone, or a dummy another bone to follow. Null for none.
 */
export type SetModelBone = { view: number, object: number, bone: number | null, };

export type ShownModel = { model: DocId, file: number, name: string, unsaved: boolean, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'model/views': 'query',
  'model/view/state': 'query',
  'model/view/open': 'edit',
  'model/view/restore': 'edit',
  'model/view/close': 'edit',
  'model/view/activate': 'edit',
  'model/view/select': 'edit',
  'model/view/unload': 'edit',
  'model/forget': 'edit',
  'model/models': 'task',
  'model/view/load': 'task',
  'model/view/revert': 'task',
  'model/view/reload': 'task',
  'model/index-sidecars': 'task',
  'model/object/add-dummy': 'edit',
  'model/object/add-bone': 'edit',
  'model/object/add-material': 'edit',
  'model/object/duplicate': 'edit',
  'model/object/delete': 'edit',
  'model/object/move': 'edit',
  'model/object/reparent': 'edit',
  'model/object/attach': 'edit',
  'model/object/pull': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'model/views': { args: null; result: Array<ModelViewInfo> }
    'model/view/state': { args: OfModelView; result: ModelViewState }
    'model/view/open': { args: null; result: number }
    'model/view/restore': { args: null; result: number }
    'model/view/close': { args: OfModelView; result: null }
    'model/view/activate': { args: OfModelView; result: null }
    'model/view/select': { args: SelectModelObjects; result: null }
    'model/view/unload': { args: OfModelView; result: null }
    'model/forget': { args: OfModel; result: null }
    'model/object/add-dummy': { args: AddDummy; result: Changes | null }
    'model/object/add-bone': { args: OfModelView; result: Changes | null }
    'model/object/add-material': { args: OfModelView; result: Changes | null }
    'model/object/duplicate': { args: OfModelObjects; result: Changes | null }
    'model/object/delete': { args: OfModelObjects; result: Changes | null }
    'model/object/move': { args: MoveModelObject; result: Changes | null }
    'model/object/reparent': { args: SetModelBone; result: Changes | null }
    'model/object/attach': { args: SetModelBone; result: Changes | null }
    'model/object/pull': { args: PullModelObjects; result: Changes | null }
  }
  interface ProjectTasks {
    'model/models': { args: OfModelFile; result: Array<string> }
    'model/view/load': { args: LoadModel; result: DocId | null }
    'model/view/revert': { args: OfModelView; result: null }
    'model/view/reload': { args: OfModelView; result: null }
    'model/index-sidecars': { args: OfModelList; result: null }
  }
}
