// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

/**
 * There are no `docs`, as it changes with the view as well.
 */
export type EsdCallers = { version: number, machine: string, isSub: boolean, found: number, };

/**
 * What a view found last.
 */
export type EsdSearchState = { 
/**
 * For the list `esd/search`. Each search has another.
 */
run: number, value: string, found: number, 
/**
 * The binders and loose files that were looked through.
 */
files: number, };

export type OfEsdView = { view: number, };

export type RunEsdSearch = { view: number, 
/**
 * A whole number, as text.
 */
value: string, 
/**
 * Only where the value is an event flag.
 */
flagsOnly: boolean, 
/**
 * Or else only the binder or file that the view shows.
 */
allFiles: boolean, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'esd/search/run': 'task',
  'esd/search/state': 'query',
  'esd/search/asked': 'query',
  'esd/search/take': 'edit',
  'esd/callers': 'query',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'esd/search/state': { args: OfEsdView; result: EsdSearchState | null }
    'esd/search/asked': { args: null; result: string | null }
    'esd/search/take': { args: null; result: string | null }
    'esd/callers': { args: OfEsdView; result: EsdCallers | null }
  }
  interface ProjectTasks {
    'esd/search/run': { args: RunEsdSearch; result: EsdSearchState }
  }
}
