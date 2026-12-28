// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { ChangedIds, Changes, DocId, Reveal, VanillaStatus } from '../contract'

/**
 * A binder with materials.
 */
export type BinderInfo = { doc: DocId, source: MaterialSource, 
/**
 * The file name without its extensions.
 */
name: string, path: string, 
/**
 * How many files are in it, also those that aren't materials.
 */
files: number, isUnsaved: boolean, };

export type CheckGameFiles = { view: number, source: GameFileSource, };

export type CheckMaterials = { scope: CheckScope, };

export type CheckResults = { 
/**
 * How many materials were checked.
 */
checked: number, errors: number, 
/**
 * The errors come first.
 */
problems: Array<FileProblem>, };

export type CheckScope = { "kind": "unsaved" } | { "kind": "binder", binder: DocId, } | { "kind": "all" };

/**
 * How a value is compared with the one that is searched.
 */
export type Comparison = "contains" | "equals" | "lessThan" | "greaterThan";

/**
 * The lists that a material has: params, and the samplers of a MATBIN or the textures of an MTD.
 */
export type EntryList = "Params" | "Samplers" | "Textures";

export type ExportFile = { file: number, 
/**
 * The whole path of the file to write.
 */
path: string, };

export type ExportModified = { 
/**
 * Null for all binders.
 */
binder: DocId | null, 
/**
 * The whole path of the file to write.
 */
path: string, };

/**
 * A file that was written.
 */
export type Exported = { 
/**
 * With `.json` at the end, also when the wanted one had none.
 */
path: string, 
/**
 * How many materials are in it.
 */
materials: number, };

export type FileProblem = { file: number, shortName: string, severity: Severity, text: string, 
/**
 * The param, sampler, texture or field it is about, for the search above the properties. Can be empty.
 */
target: string, };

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

export type ImportFile = { 
/**
 * The view that selects the new material and has the edit in its history.
 */
view: number, 
/**
 * The new material comes after this one, in its binder and folder.
 */
near: number, 
/**
 * The whole path of the file to read.
 */
path: string, };

/**
 * What an edit of the results of a search did.
 */
export type MassEdit = { changed: number, 
/**
 * Those that the input doesn't fit, or that aren't there any more.
 */
skipped: number, };

/**
 * What the panels around the properties of a material show. It changes with its `docs` and, after a scan, with every
 * `view-changed`.
 */
export type MaterialInfo = { 
/**
 * The name in the binder, a whole path.
 */
key: string, shortName: string, source: MaterialSource, isUnsaved: boolean, 
/**
 * Against the game's own file.
 */
vanilla: VanillaStatus, 
/**
 * Their texts are `MAT_Kind_<kind>`.
 */
kinds: Array<string>, 
/**
 * The short name of the shader. Empty without one.
 */
shader: string, 
/**
 * How many models use it. Null when the models weren't scanned.
 */
usedBy: number | null, 
/**
 * The names of what the game's material has and this one doesn't. `material/entries/restore` adds them.
 */
removed: Array<string>, 
/**
 * The params that all other materials of the shader have and this one doesn't. `material/entries/add-missing` adds
 * them, and `missingTextures`.
 */
missingParams: Array<string>, 
/**
 * The same for samplers or textures.
 */
missingTextures: Array<string>, problems: Array<MaterialProblem>, version: number, docs: Array<DocId>, };

/**
 * What is in the file that a model gets for a path (`ModelPropertyDecorators.MaterialPreview`).
 */
export type MaterialPreview = { 
/**
 * Null when there is no such file.
 */
material: PreviewedMaterial | null, docs: Array<DocId>, };

/**
 * Something wrong with a material.
 */
export type MaterialProblem = { severity: Severity, text: string, 
/**
 * The param, sampler, texture or field it is about, for the search above the properties. Can be empty.
 */
target: string, };

/**
 * A search for materials (`MaterialQuery.cs`). All texts that aren't blank must be found, without regard to case.
 */
export type MaterialQuery = { 
/**
 * In the short name.
 */
material: string, 
/**
 * In the path of the shader.
 */
shader: string, 
/**
 * In the name of a param, or the type of a sampler or texture.
 */
entry: string, 
/**
 * In the value of that param.
 */
value: string, 
/**
 * In the path of that sampler or texture.
 */
path: string, comparison: Comparison, 
/**
 * The texts have to be equal.
 */
exact: boolean, };

/**
 * What the Shader Information tool shows, but for the missing entries, which `material/file` has.
 */
export type MaterialShader = { 
/**
 * The short name of the shader. Empty without one.
 */
name: string, 
/**
 * Whether the program knows what this shader does.
 */
isKnown: boolean, 
/**
 * How it moves the vertices. Null when it doesn't.
 */
deformer: string | null, slots: Array<MaterialSlot>, version: number, docs: Array<DocId>, };

/**
 * A texture slot of the shader or of the material.
 */
export type MaterialSlot = { slot: number, 
/**
 * The type of the material's sampler or texture. Null when the material has nothing for the slot.
 */
sampler: string | null, 
/**
 * The UV group of the slot, and the material's param that tiles it.
 */
group: string | null, tilingParam: string | null, 
/**
 * The value of that param. Null when the material doesn't have it.
 */
tiling: string | null, uvSet: string | null, uses: Array<string>, };

/**
 * Which of the two formats a material has. The games up to Sekiro have MTDs, the later ones MATBINs, some both.
 */
export type MaterialSource = "MTD" | "MATBIN";

export type OfBinder = { 
/**
 * Null for all binders.
 */
binder: DocId | null, };

export type OfEntryText = { file: number, list: EntryList, index: number, };

/**
 * A material file.
 */
export type OfFile = { file: number, };

export type OfMaterialPath = { 
/**
 * As a model has it. Only the file name counts.
 */
path: string, };

export type PreviewedMaterial = { 
/**
 * The file name with its extension.
 */
name: string, source: MaterialSource, shader: string, 
/**
 * The source path of a MATBIN, the description of an MTD.
 */
note: string, 
/**
 * The names and values.
 */
params: Array<[string, string]>, 
/**
 * The types and paths of the samplers or textures.
 */
textures: Array<[string, string]>, };

export type ReplacePaths = { view: number, 
/**
 * In any case.
 */
find: string, replace: string, };

export type ReplaceValues = { view: number, operation: ValueOperation, 
/**
 * One number for all components of a value, or one for each.
 */
input: string, };

/**
 * A material, or an entry in one when the search was for entries.
 */
export type SearchHit = { file: number, 
/**
 * The name of the entry, for the search above the properties. Null for a material.
 */
entry: string | null, label: string, };

export type SearchMaterials = { 
/**
 * Its kind of binders is searched, and `edit-values` and `edit-paths` in this view are for the results.
 */
view: number, 
/**
 * Null searches all of them.
 */
binder: DocId | null, query: MaterialQuery, };

export type SearchResults = { 
/**
 * How many there are in all. Of more than 20000 only the first ones are in `hits`.
 */
total: number, 
/**
 * In how many materials they are.
 */
materials: number, 
/**
 * How many of them are params, whose values can be edited together.
 */
params: number, 
/**
 * How many are samplers or textures, whose paths can be edited together.
 */
paths: number, hits: Array<SearchHit>, };

/**
 * How bad it is.
 */
export type Severity = "error" | "warning";

/**
 * What is done to the values that a search found (`MaterialValueEdit`).
 */
export type ValueOperation = "set" | "add" | "multiply";

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'material/binders': 'query',
  'material/file': 'query',
  'material/check': 'task',
  'material/reload/check': 'task',
  'material/preview': 'query',
  'material/search': 'task',
  'material/search/edit-values': 'edit',
  'material/search/edit-paths': 'edit',
  'material/shader': 'query',
  'material/file/json': 'query',
  'material/entry/json': 'query',
  'material/file/export': 'task',
  'material/file/import': 'task',
  'material/modified-count': 'query',
  'material/export-modified': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'material/binders': { args: null; result: Array<BinderInfo> }
    'material/file': { args: OfFile; result: MaterialInfo }
    'material/preview': { args: OfMaterialPath; result: MaterialPreview }
    'material/search/edit-values': { args: ReplaceValues; result: MassEdit }
    'material/search/edit-paths': { args: ReplacePaths; result: MassEdit }
    'material/shader': { args: OfFile; result: MaterialShader }
    'material/file/json': { args: OfFile; result: string }
    'material/entry/json': { args: OfEntryText; result: string }
    'material/modified-count': { args: OfBinder; result: number }
  }
  interface ProjectTasks {
    'material/check': { args: CheckMaterials; result: CheckResults }
    'material/reload/check': { args: CheckGameFiles; result: GameFileChecks }
    'material/search': { args: SearchMaterials; result: SearchResults }
    'material/file/export': { args: ExportFile; result: Exported }
    'material/file/import': { args: ImportFile; result: Changes | null }
    'material/export-modified': { args: ExportModified; result: Exported }
  }
}
