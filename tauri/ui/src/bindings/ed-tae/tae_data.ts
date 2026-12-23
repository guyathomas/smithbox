// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'tae/scan': 'task',
} as const

declare module '$lib/api' {
  interface ProjectTasks {
    'tae/scan': { args: null; result: null }
  }
}
