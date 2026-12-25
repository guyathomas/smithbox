// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type BinderSearch = { view: number, text: string, exact: boolean, textures: boolean, };

export type BinderSearchState = { folder: string, results: Array<FoundInBinder>, 
/**
 * Not everything was found: there is more than is kept.
 */
isFull: boolean, done: number, count: number, };

/**
 * An entry with the name, or a texture. One in a loose TPF has no key.
 */
export type FoundInBinder = { path: string, 
/**
 * Of the entry, or of the TPF that the texture is in.
 */
key: string | null, texture: string | null, };

export type OfFileView = { view: number, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'file/search': 'task',
  'file/search/state': 'query',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'file/search/state': { args: OfFileView; result: BinderSearchState | null }
  }
  interface ProjectTasks {
    'file/search': { args: BinderSearch; result: null }
  }
}
