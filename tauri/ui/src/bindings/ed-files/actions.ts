// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type FileRoots = { game: string, project: string, };

/**
 * Goes to a bookmark. One that is gone is in the log.
 */
export type GoToBookmark = { view: number, path: string, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'file/bookmarks': 'query',
  'file/bookmark/toggle': 'task',
  'file/bookmark/go': 'edit',
  'file/copy-to-project': 'task',
  'file/show-on-disk': 'task',
  'file/roots': 'query',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'file/bookmarks': { args: null; result: Array<string> }
    'file/bookmark/go': { args: GoToBookmark; result: null }
    'file/roots': { args: null; result: FileRoots }
  }
  interface ProjectTasks {
    'file/bookmark/toggle': { args: string; result: null }
    'file/copy-to-project': { args: string; result: null }
    'file/show-on-disk': { args: string; result: null }
  }
}
