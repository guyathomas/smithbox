// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

/**
 * Who starts the event of a view. There are no `docs`, as names come from many editors.
 */
export type EmevdCallers = { version: number, 
/**
 * `10002000 name`
 */
event: string, id: number, file: string, 
/**
 * Other files start it too, so `emevd/callers/find` has to look through them.
 */
shared: boolean, 
/**
 * For the list `emevd/callers`. Null for one that isn't shared.
 */
run: number | null, 
/**
 * Null when nobody has looked yet.
 */
found: number | null, };

export type EmevdMassEdit = { from: number, 
/**
 * Null for one value.
 */
to: number | null, 
/**
 * Null for any argument, `None` for those without a known role.
 */
role: "None" | "Entity" | "EventFlag" | "Param" | "Text" | "MapId" | "MapPart" | null, 
/**
 * Only rows of this param. Empty for any.
 */
param: string, 
/**
 * The key of an instruction, or a part of its name. Empty for any.
 */
instruction: string, 
/**
 * Also the events that an Initialize Event starts.
 */
callTargets: boolean, 
/**
 * Adds the number to each value, instead of putting it there.
 */
add: boolean, number: number, scope: EmevdScope, };

/**
 * The preview of a view.
 */
export type EmevdMassEditState = { 
/**
 * For the list `emevd/mass-edit`. Each preview has another.
 */
run: number, 
/**
 * What it was made with, and what is applied.
 */
edit: EmevdMassEdit, 
/**
 * `100-199 plus 1000`
 */
subject: string, found: number, files: number, 
/**
 * Those whose argument can't hold the new value. They are never changed.
 */
misfits: number, 
/**
 * How many are going to be changed.
 */
included: number, };

export type EmevdMassEdited = { changed: number, files: number, 
/**
 * Those that were edited since the preview, and left alone.
 */
stale: number, };

export type EmevdProblemKind = "SkipPastEnd" | "GotoNoLabel" | "ParamNoInstruction" | "ParamNotOnArg" | "Undecoded" | "CallTooFewArgs" | "UnallocatedFlag" | "OwnFlagUnallocated" | "OwnFlagShared";

/**
 * The problems of the file that a view shows. There are no `docs`: a line can start an event of another file.
 */
export type EmevdProblems = { version: number, file: string, count: number, 
/**
 * How many there are of each kind.
 */
kinds: Array<[EmevdProblemKind, number]>, };

/**
 * Where to look.
 */
export type EmevdScope = "Event" | "File" | "AllFiles";

export type EmevdSearchQuery = { 
/**
 * Null finds every line of the instruction.
 */
value: number | null, 
/**
 * Its key, such as `2003[66]`, or a part of its name. Empty for any.
 */
instruction: string, 
/**
 * Also decimals that are equal to the value.
 */
matchFloats: boolean, scope: EmevdScope, };

/**
 * What a view found last.
 */
export type EmevdSearchState = { 
/**
 * For the list `emevd/search`. Each search has another.
 */
run: number, 
/**
 * `value 71 in 'Set Event Flag'`
 */
subject: string, found: number, };

export type IncludeEmevdChanges = { view: number, run: number, 
/**
 * The ids of rows. Null for all.
 */
changes: Array<number> | null, included: boolean, };

export type OfEmevdMassEdit = { view: number, run: number, };

export type OfEmevdView = { view: number, };

export type PreviewEmevdMassEdit = { view: number, edit: EmevdMassEdit, };

export type RunEmevdSearch = { view: number, query: EmevdSearchQuery, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'emevd/search/run': 'task',
  'emevd/search/state': 'query',
  'emevd/search/clear': 'edit',
  'emevd/search/asked': 'query',
  'emevd/search/take': 'edit',
  'emevd/callers': 'query',
  'emevd/callers/find': 'task',
  'emevd/mass-edit/preview': 'task',
  'emevd/mass-edit/state': 'query',
  'emevd/mass-edit/include': 'edit',
  'emevd/mass-edit/clear': 'edit',
  'emevd/mass-edit/apply': 'edit',
  'emevd/problems': 'query',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'emevd/search/state': { args: OfEmevdView; result: EmevdSearchState | null }
    'emevd/search/clear': { args: OfEmevdView; result: null }
    'emevd/search/asked': { args: null; result: string | null }
    'emevd/search/take': { args: null; result: string | null }
    'emevd/callers': { args: OfEmevdView; result: EmevdCallers | null }
    'emevd/mass-edit/state': { args: OfEmevdView; result: EmevdMassEditState | null }
    'emevd/mass-edit/include': { args: IncludeEmevdChanges; result: EmevdMassEditState }
    'emevd/mass-edit/clear': { args: OfEmevdView; result: null }
    'emevd/mass-edit/apply': { args: OfEmevdMassEdit; result: EmevdMassEdited }
    'emevd/problems': { args: OfEmevdView; result: EmevdProblems | null }
  }
  interface ProjectTasks {
    'emevd/search/run': { args: RunEmevdSearch; result: EmevdSearchState | null }
    'emevd/callers/find': { args: OfEmevdView; result: number }
    'emevd/mass-edit/preview': { args: PreviewEmevdMassEdit; result: EmevdMassEditState }
  }
}
