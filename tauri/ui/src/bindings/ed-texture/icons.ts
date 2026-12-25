// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

/**
 * The icon that a field of a param shows.
 */
export type IconOf = { 
/**
 * The name of the icon configuration, or the type of the layouts of Dark Souls II.
 */
group: string, 
/**
 * The starts of the names that the row can have it under, in this order.
 */
prefixes: Array<string>, id: number, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'texture/icon/version': 'query',
  'texture/icon/picture': 'task',
  'texture/icon/reload': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'texture/icon/version': { args: null; result: string }
    'texture/icon/reload': { args: null; result: null }
  }
  interface ProjectTasks {
    'texture/icon/picture': { args: IconOf; result: ArrayBuffer }
  }
}
