// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { ChangedIds, Changes, DocId, Reveal } from '../contract'

export type CheckName = { file: number, 
/**
 * The short name, as it was typed.
 */
name: string, usage: NameUse, };

/**
 * The lists that a material has: params, and the samplers of a MATBIN or the textures of an MTD.
 */
export type EntryList = "Params" | "Samplers" | "Textures";

export type FixKey = { view: number, file: number, 
/**
 * The path of the row that has the key, `Key` or `Params[3].Key`.
 */
path: string, };

/**
 * A material file, and the view whose history gets the edit.
 */
export type InView = { view: number, file: number, };

/**
 * Which of the two formats a material has. The games up to Sekiro have MTDs, the later ones MATBINs, some both.
 */
export type MaterialSource = "MTD" | "MATBIN";

/**
 * An open view.
 */
export type MaterialViewInfo = { view: number, 
/**
 * The one that links use.
 */
active: boolean, 
/**
 * The short name of the selected material.
 */
shown: string | null, };

/**
 * What a view shows. It changes with every `view-changed` of the view, and with its `docs`.
 */
export type MaterialViewState = { view: number, source: MaterialSource, 
/**
 * The kinds that the project has binders of. A tab for the others would be empty.
 */
sources: Array<MaterialSource>, binder: DocId | null, binderName: string | null, file: number | null, 
/**
 * The name of the file in the binder, a whole path.
 */
key: string | null, shortName: string | null, parameterSearch: PropertySearch, textureSearch: PropertySearch, containerSearch: PropertySearch, fileSearch: PropertySearch, 
/**
 * Only materials that are all of these are listed. Their texts are `MAT_Kind_<kind>`.
 */
kinds: Array<string>, 
/**
 * All that there are, in their order.
 */
allKinds: Array<string>, version: number, docs: Array<DocId>, };

/**
 * Whether a file can get a name. Neither a problem nor a result: it is the name the file has.
 */
export type NameCheck = { 
/**
 * Why it can't, for the user.
 */
problem: string | null, 
/**
 * The whole path the file would have in the binder.
 */
result: string | null, };

export type NameFile = { view: number, file: number, 
/**
 * The short name.
 */
name: string, };

/**
 * What a name is for.
 */
export type NameUse = "Duplicate" | "Rename";

export type OfEntry = { view: number, file: number, list: EntryList, index: number, };

/**
 * A material file.
 */
export type OfFile = { file: number, };

export type OfView = { view: number, };

export type PasteEntry = { view: number, file: number, list: EntryList, 
/**
 * The entry comes to be here. One behind the end is the end.
 */
index: number, 
/**
 * In place of the entry that is there.
 */
over: boolean, 
/**
 * What `material/entry/json` gave.
 */
text: string, };

export type PasteFile = { view: number, file: number, 
/**
 * What `material/file/json` gave.
 */
text: string, };

/**
 * What is typed above a list or the properties. For those, `val:` before it looks for values.
 */
export type PropertySearch = { text: string, 
/**
 * The whole text, not a part of it.
 */
exact: boolean, };

/**
 * Which part of a material a property grid shows.
 */
export type PropertySection = "Parameters" | "Textures";

/**
 * For the search above a list.
 */
export type SearchMaterialList = { view: number, list: SearchedMaterials, text: string, 
/**
 * The whole text, not a part of it.
 */
exact: boolean, };

/**
 * For the search above the properties.
 */
export type SearchProperties = { view: number, 
/**
 * Null for the parameters and the textures.
 */
section: PropertySection | null, text: string, 
/**
 * The whole text, not a part of it.
 */
exact: boolean, };

/**
 * The lists that have a search of their own.
 */
export type SearchedMaterials = "Containers" | "Files";

export type SelectBinder = { view: number, binder: DocId, };

export type SelectSource = { view: number, source: MaterialSource, };

export type SetTexture = { view: number, file: number, 
/**
 * Of the sampler or texture.
 */
index: number, 
/**
 * The name of the texture.
 */
texture: string, };

export type ShowMaterialKinds = { view: number, kinds: Array<string>, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'material/views': 'query',
  'material/view/state': 'query',
  'material/view/open': 'edit',
  'material/view/close': 'edit',
  'material/view/activate': 'edit',
  'material/view/select-source': 'edit',
  'material/view/select-binder': 'edit',
  'material/view/select-file': 'edit',
  'material/view/search': 'edit',
  'material/view/search-list': 'edit',
  'material/view/show-kinds': 'edit',
  'material/file/unique-name': 'query',
  'material/file/name-problem': 'query',
  'material/file/duplicate': 'edit',
  'material/file/rename': 'edit',
  'material/file/delete': 'edit',
  'material/file/revert': 'edit',
  'material/file/paste': 'edit',
  'material/entry/paste': 'edit',
  'material/entry/revert': 'edit',
  'material/entry/set-texture': 'edit',
  'material/entry/fix-key': 'edit',
  'material/entries/restore': 'edit',
  'material/entries/add-missing': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'material/views': { args: null; result: Array<MaterialViewInfo> }
    'material/view/state': { args: OfView; result: MaterialViewState }
    'material/view/open': { args: null; result: number }
    'material/view/close': { args: OfView; result: null }
    'material/view/activate': { args: OfView; result: null }
    'material/view/select-source': { args: SelectSource; result: null }
    'material/view/select-binder': { args: SelectBinder; result: null }
    'material/view/select-file': { args: InView; result: null }
    'material/view/search': { args: SearchProperties; result: null }
    'material/view/search-list': { args: SearchMaterialList; result: null }
    'material/view/show-kinds': { args: ShowMaterialKinds; result: null }
    'material/file/unique-name': { args: OfFile; result: string }
    'material/file/name-problem': { args: CheckName; result: NameCheck }
    'material/file/duplicate': { args: NameFile; result: Changes | null }
    'material/file/rename': { args: NameFile; result: Changes | null }
    'material/file/delete': { args: InView; result: Changes | null }
    'material/file/revert': { args: InView; result: Changes | null }
    'material/file/paste': { args: PasteFile; result: Changes | null }
    'material/entry/paste': { args: PasteEntry; result: Changes | null }
    'material/entry/revert': { args: OfEntry; result: Changes | null }
    'material/entry/set-texture': { args: SetTexture; result: Changes | null }
    'material/entry/fix-key': { args: FixKey; result: Changes | null }
    'material/entries/restore': { args: InView; result: Changes | null }
    'material/entries/add-missing': { args: InView; result: Changes | null }
  }
}
