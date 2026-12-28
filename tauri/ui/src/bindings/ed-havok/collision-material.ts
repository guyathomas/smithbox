// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'havok/collision/surfaces': 'query',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'havok/collision/surfaces': { args: null; result: Array<[number, string | null]> | null }
  }
}
