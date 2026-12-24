// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { ChangedIds, Changes, DocId, Reveal } from '../contract'

export type AddTpf = { view: number, 
/**
 * The container.
 */
doc: DocId, 
/**
 * The new one is made like this and comes after it. Null takes the first TPF.
 */
like: number | null, };

export type OfTexture = { texture: number, };

export type OfTextureView = { view: number, };

export type PasteTextures = { view: number, tpf: number, 
/**
 * The texture that the copies come after. Null puts them at the end.
 */
after: number | null, };

export type RenameTpf = { view: number, tpf: number, 
/**
 * Without folder and extensions, which stay.
 */
name: string, };

export type SelectContainer = { view: number, 
/**
 * Of the container in the lists of files.
 */
path: string, };

/**
 * A texture, and the view that shows it or whose history gets the edit.
 */
export type TextureInView = { view: number, texture: number, };

/**
 * An open view.
 */
export type TextureViewInfo = { view: number, 
/**
 * The one that links use.
 */
active: boolean, 
/**
 * The name of the selected texture.
 */
shown: string | null, };

/**
 * What a view shows. It changes with every `view-changed` of the view, and with its document.
 */
export type TextureViewState = { view: number, 
/**
 * The path of the container.
 */
container: string | null, 
/**
 * Null when the container isn't open: `texture/view/read` opens it.
 */
doc: DocId | null, tpf: number | null, texture: number | null, 
/**
 * How many textures "Paste" adds.
 */
copied: number, version: number, };

/**
 * A TPF, and the view that shows it or whose history gets the edit.
 */
export type TpfInView = { view: number, tpf: number, };

export type TpfName = { tpf: number, 
/**
 * Without folder and extensions.
 */
name: string, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'texture/views': 'query',
  'texture/view/state': 'query',
  'texture/view/open': 'edit',
  'texture/view/close': 'edit',
  'texture/view/activate': 'edit',
  'texture/view/select-container': 'edit',
  'texture/view/select-tpf': 'edit',
  'texture/view/select-texture': 'edit',
  'texture/view/read': 'task',
  'texture/tpf/add-empty': 'edit',
  'texture/tpf/duplicate': 'edit',
  'texture/tpf/delete': 'edit',
  'texture/tpf/name-problem': 'query',
  'texture/tpf/rename': 'edit',
  'texture/entry/duplicate': 'edit',
  'texture/entry/delete': 'edit',
  'texture/entry/copy': 'edit',
  'texture/entry/paste': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'texture/views': { args: null; result: Array<TextureViewInfo> }
    'texture/view/state': { args: OfTextureView; result: TextureViewState }
    'texture/view/open': { args: null; result: number }
    'texture/view/close': { args: OfTextureView; result: null }
    'texture/view/activate': { args: OfTextureView; result: null }
    'texture/view/select-container': { args: SelectContainer; result: null }
    'texture/view/select-tpf': { args: TpfInView; result: null }
    'texture/view/select-texture': { args: TextureInView; result: null }
    'texture/tpf/add-empty': { args: AddTpf; result: Changes | null }
    'texture/tpf/duplicate': { args: TpfInView; result: Changes | null }
    'texture/tpf/delete': { args: TpfInView; result: Changes | null }
    'texture/tpf/name-problem': { args: TpfName; result: string | null }
    'texture/tpf/rename': { args: RenameTpf; result: Changes | null }
    'texture/entry/duplicate': { args: TextureInView; result: Changes | null }
    'texture/entry/delete': { args: TextureInView; result: Changes | null }
    'texture/entry/copy': { args: OfTexture; result: null }
    'texture/entry/paste': { args: PasteTextures; result: Changes | null }
  }
  interface ProjectTasks {
    'texture/view/read': { args: OfTextureView; result: null }
  }
}
