// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type ExportMaterialTexture = { 
/**
 * The name of the texture, or its path in a material.
 */
name: string, 
/**
 * The file of the model that uses it. It and those beside it are looked at first, without a scan.
 */
model: string | null, 
/**
 * Without it nothing is written over a file that is there.
 */
overwrite: boolean, };

export type ExportedMaterialTexture = { file: string, 
/**
 * The question whether to write over the file, which is there. Nothing was written then.
 */
exists: string | null, };

/**
 * Where a texture is.
 */
export type FoundTexture = { name: string, 
/**
 * The paths of the containers that have it. None when there is no such texture, or no scan yet.
 */
containers: Array<string>, };

/**
 * A model that uses a material.
 */
export type MaterialUse = { 
/**
 * The path of the container that the model is in.
 */
container: string, container_name: string, 
/**
 * `Character`, `Asset`, `Part` or `MapPiece`.
 */
kind: string, 
/**
 * The file in the container.
 */
flver: string, };

/**
 * The materials of a model.
 */
export type ModelMaterials = { kind: string, 
/**
 * Their short names.
 */
materials: Array<string>, };

export type OfName = { name: string, };

export type PreviewTexture = { name: string, 
/**
 * The most pixels in either direction.
 */
size: number, 
/**
 * Reads the texture again.
 */
reload: boolean, };

/**
 * For the list to pick a texture from.
 */
export type SearchTextures = { text: string, 
/**
 * The first one to give, of those that are found.
 */
start: number, count: number, };

/**
 * How old the scan is and what it found.
 */
export type TextureIndexState = { 
/**
 * In UTC, as in ISO 8601. Null before the first scan.
 */
scannedAt: string | null, 
/**
 * A file with textures in the project's folder was written since.
 */
isStale: boolean, names: number, };

/**
 * A part of the texture names that have a text in them.
 */
export type TextureNames = { 
/**
 * How many there are in all.
 */
total: number, names: Array<FoundTexture>, };

/**
 * What is known of a texture.
 */
export type TextureState = { name: string, 
/**
 * The paths of the containers that have it.
 */
containers: Array<string>, 
/**
 * Shows it in the Texture Viewer. Null when it isn't known where it is.
 */
link: string | null, };

/**
 * How old the scan is and what it went through.
 */
export type UsageState = { 
/**
 * In UTC, as in ISO 8601. Null before the first scan.
 */
scannedAt: string | null, 
/**
 * A model in the project's folder was written since.
 */
isStale: boolean, containers: number, flvers: number, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'material/usage': 'query',
  'material/usage/scan': 'task',
  'material/usage/of': 'query',
  'material/usage/model': 'query',
  'material/textures': 'query',
  'material/textures/scan': 'task',
  'material/textures/search': 'query',
  'material/textures/find': 'query',
  'material/textures/preview': 'task',
  'material/textures/export': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'material/usage': { args: null; result: UsageState }
    'material/usage/of': { args: OfName; result: Array<MaterialUse> }
    'material/usage/model': { args: OfName; result: ModelMaterials | null }
    'material/textures': { args: null; result: TextureIndexState }
    'material/textures/search': { args: SearchTextures; result: TextureNames }
    'material/textures/find': { args: OfName; result: TextureState }
  }
  interface ProjectTasks {
    'material/usage/scan': { args: null; result: UsageState }
    'material/textures/scan': { args: null; result: TextureIndexState }
    'material/textures/preview': { args: PreviewTexture; result: ArrayBuffer }
    'material/textures/export': { args: ExportMaterialTexture; result: ExportedMaterialTexture }
  }
}
