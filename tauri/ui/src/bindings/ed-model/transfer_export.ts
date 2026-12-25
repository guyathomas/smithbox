// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type ChangeDummyIds = { view: number, targets: ModelDummyTargets, operation: ModelDummyOperation, value: number, };

export type CopyIntoModel = { view: number, from: ModelCopyFrom, options: ModelCopyOptions, };

export type ExportModelData = { view: number, selectedOnly: boolean, dummies: boolean, materials: boolean, 
/**
 * The whole path of the file to write. Null for the clipboard.
 */
path: string | null, };

export type ExportObj = { view: number, id: number, 
/**
 * The places of the meshes to leave out.
 */
without: Array<number>, };

export type FindSourceDummies = { view: number, 
/**
 * Numbers and ranges.
 */
ids: string, };

export type FindUsedBy = { vanilla: boolean, model: string, 
/**
 * Whether to find every model with the text in its name.
 */
loose: boolean, };

export type LoadModelData = { view: number, 
/**
 * The whole path of a file. Null for the clipboard.
 */
path: string | null, };

/**
 * The file that a view has loaded.
 */
export type LoadedModelData = { id: number, name: string, sourceModel: string | null, game: string | null, 
/**
 * The game of the project, when the data is from another one.
 */
otherGame: string | null, dummies: number, materials: number, };

/**
 * What to copy.
 */
export type ModelCopyFrom = { "kind": "Model", id: number, dummies: Array<number>, materials: Array<number>, } | { "kind": "File", id: number, };

export type ModelCopyMaterials = "AddRenamed" | "ReplaceSameName";

export type ModelCopyOptions = { missingBone: ModelMissingBone, 
/**
 * Added to the reference ID of each dummy.
 */
idOffset: number, materials: ModelCopyMaterials, copyGx: boolean, };

/**
 * What a copy did, or would do.
 */
export type ModelCopyReport = { dummies: number, materialsAdded: number, materialsReplaced: number, gxLists: number, 
/**
 * Why dummies are left out, one text for each.
 */
skipped: Array<string>, 
/**
 * The bones that the dummies name and the model doesn't have.
 */
missingBones: Array<string>, };

export type ModelCopySource = { 
/**
 * Another one each time a model is picked.
 */
id: number, file: number, fileName: string, name: string, models: Array<string>, dummies: Array<ModelSourceDummy>, 
/**
 * A text for each.
 */
materials: Array<string>, };

export type ModelDummiesOf = { view: number, 
/**
 * Reference IDs as numbers and ranges.
 */
ids: string, };

export type ModelDummyOperation = "Offset" | "Set";

/**
 * What a change is going to do.
 */
export type ModelDummyPlan = { targets: number, changes: number, 
/**
 * Some of the changes, as old and new ID.
 */
examples: Array<[number, number]>, 
/**
 * How many can't have their new ID. Nothing can be changed then.
 */
outOfRange: number, 
/**
 * How many of the new IDs other dummies have. The games group dummies that way.
 */
shared: number, };

export type ModelDummyState = { count: number, 
/**
 * How many have one of the IDs that were asked for.
 */
matching: number, selected: number, 
/**
 * The reference IDs of the selected ones, each once.
 */
selectedIds: Array<number>, };

/**
 * Which dummies to change.
 */
export type ModelDummyTargets = { "kind": "Selected" } | { "kind": "WithIds", ids: string, };

/**
 * What to do with a dummy whose bone the model doesn't have.
 */
export type ModelMissingBone = "Skip" | "TopLevel";

export type ModelSourceDummy = { id: number, 
/**
 * With the bones.
 */
text: string, };

/**
 * The model that a view shows, to copy into and to export from.
 */
export type ModelTransferTarget = { name: string, dummies: number, materials: number, selectedDummies: number, selectedMaterials: number, };

export type ObjMesh = { material: string, vertices: number, };

export type ObjSource = { 
/**
 * Another one each time a model is chosen.
 */
id: number, name: string, meshes: Array<ObjMesh>, };

export type OfModelView = { view: number, };

/**
 * Reads a model with its unsaved edits.
 */
export type PickModelSource = { view: number, file: number, 
/**
 * Which of the file's models. Null for the one that is named like the file, or else the first.
 */
name: string | null, };

export type PickObjSource = { view: number, file: number, };

export type UsedByCounts = { 
/**
 * For the list `model/used-by`. It changes when the maps are read again.
 */
id: number, parts: number, maps: number, models: number, };

export type UsedByFiles = { 
/**
 * Whether the maps are those of the game, without the changes of the project.
 */
vanilla: boolean, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'model/transfer/pick': 'task',
  'model/transfer/source': 'query',
  'model/transfer/find-dummies': 'query',
  'model/transfer/target': 'query',
  'model/transfer/plan': 'query',
  'model/transfer/copy': 'edit',
  'model/transfer/export': 'task',
  'model/transfer/load': 'task',
  'model/transfer/loaded': 'query',
  'model/obj/use-shown': 'edit',
  'model/obj/pick': 'task',
  'model/obj/source': 'query',
  'model/obj/export': 'task',
  'model/used-by/name': 'query',
  'model/used-by/read': 'task',
  'model/used-by/index': 'query',
  'model/used-by/found': 'query',
  'model/dummies/state': 'query',
  'model/dummies/select': 'edit',
  'model/dummies/plan': 'query',
  'model/dummies/change': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'model/transfer/source': { args: OfModelView; result: ModelCopySource | null }
    'model/transfer/find-dummies': { args: FindSourceDummies; result: Array<number> | null }
    'model/transfer/target': { args: OfModelView; result: ModelTransferTarget | null }
    'model/transfer/plan': { args: CopyIntoModel; result: ModelCopyReport | null }
    'model/transfer/copy': { args: CopyIntoModel; result: ModelCopyReport | null }
    'model/transfer/loaded': { args: OfModelView; result: LoadedModelData | null }
    'model/obj/use-shown': { args: OfModelView; result: null }
    'model/obj/source': { args: OfModelView; result: ObjSource | null }
    'model/used-by/name': { args: OfModelView; result: string | null }
    'model/used-by/index': { args: UsedByFiles; result: UsedByCounts | null }
    'model/used-by/found': { args: FindUsedBy; result: UsedByCounts | null }
    'model/dummies/state': { args: ModelDummiesOf; result: ModelDummyState | null }
    'model/dummies/select': { args: ModelDummiesOf; result: null }
    'model/dummies/plan': { args: ChangeDummyIds; result: ModelDummyPlan | null }
    'model/dummies/change': { args: ChangeDummyIds; result: number }
  }
  interface ProjectTasks {
    'model/transfer/pick': { args: PickModelSource; result: null }
    'model/transfer/export': { args: ExportModelData; result: string }
    'model/transfer/load': { args: LoadModelData; result: null }
    'model/obj/pick': { args: PickObjSource; result: null }
    'model/obj/export': { args: ExportObj; result: string }
    'model/used-by/read': { args: UsedByFiles; result: UsedByCounts }
  }
}
