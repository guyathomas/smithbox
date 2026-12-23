// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

/**
 * The answer to one dialog, in the order they come up.
 */
export type PlatformAnswer = { "kind": "Paths", paths: Array<string>, } | { "kind": "Confirm", yes: boolean, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'test/answer-dialogs': 'task',
  'test/dialogs': 'task',
} as const

declare module '$lib/api' {
  interface AppTasks {
    'test/answer-dialogs': { args: Array<PlatformAnswer>; result: null }
    'test/dialogs': { args: null; result: Array<string> }
  }
}
