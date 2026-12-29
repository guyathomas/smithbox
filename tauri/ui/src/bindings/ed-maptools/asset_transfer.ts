// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { DocId } from '../contract'

export type AddMapTextures = { 
/**
 * The name of the map whose binders get them.
 */
map: string, textures: Array<CopyMapTexture>, review?: MapTextureReview, };

/**
 * What came of copying textures, for the page.
 */
export type AddedMapTextures = { text: string, errors: Array<string>, };

/**
 * A texture to copy, and the binder it is copied from.
 */
export type CopyMapTexture = { name: string, source: string, };

export type DirtyBinder = { path: string, doc: DocId, version: number, };

export type FindMapParts = { source: DocId, search: string, exact: boolean, 
/**
 * Only those that are selected in a view.
 */
selected: number | null, };

/**
 * The found textures are the page's, which has them searched here.
 */
export type FindMapTextures = { names: Array<string>, search: string, exact: boolean, };

/**
 * Whether the parts of a game bring textures along.
 */
export type MapPartTextures = "Copy" | "Shared" | "Unsupported";

export type MapPartTransferArgs = { 
/**
 * The view whose map gets the parts.
 */
view: number, 
/**
 * The map that has them.
 */
source: DocId | null, parts: Array<number>, };

/**
 * What a transfer will do, to confirm it.
 */
export type MapPartTransferPlan = { source: string, target: string, sourceDoc: DocId, targetDoc: DocId, sourceVersion: number, targetVersion: number, parts: Array<number>, 
/**
 * How many parts are copied.
 */
count: number, 
/**
 * Both maps read their map pieces from one folder, so none gets a new model.
 */
isSameFolder: boolean, ports: Array<MapPiecePort>, problems: Array<string>, 
/**
 * How many map pieces stay behind, as their models can't be copied.
 */
skipped: number, };

/**
 * What was done, for the page.
 */
export type MapPartTransferReport = { text: string, problems: Array<string>, };

export type MapPartTransferState = { target: MapPartTransferTarget | null, 
/**
 * The map whose folder has the map pieces of both, which then stay as they are.
 */
sameFolder: string | null, 
/**
 * Whether the map pieces of the game can be copied.
 */
canPort: boolean, textures: MapPartTextures, 
/**
 * How many the source has.
 */
pieces: number, objects: number, 
/**
 * How many of those that were asked about are there and can be copied.
 */
checkedPieces: number, checkedObjects: number, };

export type MapPartTransferTarget = { map: DocId, name: string, alias: string, };

/**
 * A model that is copied for the target map.
 */
export type MapPiecePort = { source: string, target: string, 
/**
 * How many of the parts have it.
 */
parts: number, };

export type MapPiecePortArgs = { 
/**
 * The map whose folder has the map piece.
 */
folder: string, 
/**
 * The name of its file.
 */
piece: string, 
/**
 * The map that gets it.
 */
map: string, 
/**
 * Of the copy. Without one it is the first that is free.
 */
number: string | null, 
/**
 * The Model Browser's selection when it opened the dialog.
 */
selection?: Stamp, };

export type MapPiecePortPlan = { number: string, 
/**
 * The name of the new file.
 */
file: string, 
/**
 * What the map calls it.
 */
modelName: string, 
/**
 * What is wrong with the number.
 */
problem: string | null, textures: MapPartTextures, };

/**
 * What came of the copy and any requested assignment.
 */
export type MapPiecePortReport = { modelName: string, text: string, problems: Array<string>, };

export type MapTextureReview = { map: string, binders: Array<string>, dirty: Array<DirtyBinder>, };

export type MapTextureScan = { 
/**
 * What the binders belong to: an area, or a map.
 */
key: string, 
/**
 * The binders of the map.
 */
targets: Array<string>, 
/**
 * How many models were read.
 */
models: number, 
/**
 * How many textures they use.
 */
used: number, 
/**
 * How many of those the map's binders have.
 */
present: number, 
/**
 * How many of those are in the files of the models.
 */
own: number, missing: Array<MissingMapTexture>, notFound: Array<UnknownMapTexture>, problems: Array<string>, };

export type MapTextureTransferMap = { name: string, 
/**
 * What the binders belong to: an area, or the map.
 */
key: string, 
/**
 * The names of the binders' files.
 */
binders: Array<string>, 
/**
 * Whether the Texture Editor has unsaved changes in one of them.
 */
hasUnsaved: boolean, };

/**
 * What can be done for the map that a view shows.
 */
export type MapTextureTransferState = { 
/**
 * Whether the textures of maps are in binders that others don't share.
 */
isSupported: boolean, 
/**
 * `None` when none is loaded.
 */
map: MapTextureTransferMap | null, };

export type MapTextureTransferView = { view: number, };

/**
 * What of the textures comes along.
 */
export type MapTexturesToCopy = { "kind": "None" } | { "kind": "Missing" } | { "kind": "Found", textures: Array<CopyMapTexture>, notFound: number, };

/**
 * A texture that another map has.
 */
export type MissingMapTexture = { name: string, 
/**
 * The binders that have it. The first is that which the path in the material names, if it does.
 */
sources: Array<string>, texturePaths: Array<string>, 
/**
 * The models, with the number of their parts behind.
 */
usedBy: Array<string>, };

export type RunMapPartTransfer = { plan: MapPartTransferPlan, textures: MapTexturesToCopy, review?: MapTextureReview, 
/**
 * The view whose map gets the parts.
 */
view: number, 
/**
 * The map that has them.
 */
source: DocId | null, parts: Array<number>, };

export type RunMapPiecePort = { textures: MapTexturesToCopy, review?: MapTextureReview, 
/**
 * The map whose folder has the map piece.
 */
folder: string, 
/**
 * The name of its file.
 */
piece: string, 
/**
 * The map that gets it.
 */
map: string, 
/**
 * Of the copy. Without one it is the first that is free.
 */
number: string | null, 
/**
 * The Model Browser's selection when it opened the dialog.
 */
selection?: Stamp, };

export type Stamp = { view: number, instance: number, target: DocId, versions: Array<[DocId, number]>, selection: Array<number>, };

/**
 * A texture that no map has, such as a light map or one of the system.
 */
export type UnknownMapTexture = { name: string, texturePath: string, usedBy: Array<string>, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'map/part-transfer/state': 'query',
  'map/part-transfer/find': 'query',
  'map/part-transfer/plan': 'query',
  'map/part-transfer/scan': 'task',
  'map/part-transfer/run': 'task',
  'map/piece-port/plan': 'query',
  'map/piece-port/scan': 'task',
  'map/piece-port/run': 'task',
  'map/texture-transfer/review': 'query',
  'map/texture-transfer/state': 'query',
  'map/texture-transfer/find': 'query',
  'map/texture-transfer/scan': 'task',
  'map/texture-transfer/add': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'map/part-transfer/state': { args: MapPartTransferArgs; result: MapPartTransferState }
    'map/part-transfer/find': { args: FindMapParts; result: Array<number> }
    'map/part-transfer/plan': { args: MapPartTransferArgs; result: MapPartTransferPlan }
    'map/piece-port/plan': { args: MapPiecePortArgs; result: MapPiecePortPlan }
    'map/texture-transfer/review': { args: string; result: MapTextureReview }
    'map/texture-transfer/state': { args: MapTextureTransferView; result: MapTextureTransferState }
    'map/texture-transfer/find': { args: FindMapTextures; result: Array<string> }
  }
  interface ProjectTasks {
    'map/part-transfer/scan': { args: MapPartTransferArgs; result: MapTextureScan }
    'map/part-transfer/run': { args: RunMapPartTransfer; result: MapPartTransferReport }
    'map/piece-port/scan': { args: MapPiecePortArgs; result: MapTextureScan }
    'map/piece-port/run': { args: RunMapPiecePort; result: MapPiecePortReport }
    'map/texture-transfer/scan': { args: MapTextureTransferView; result: MapTextureScan }
    'map/texture-transfer/add': { args: AddMapTextures; result: AddedMapTextures }
  }
}
