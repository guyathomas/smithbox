// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type FoundRows = { 
/**
 * Another one each time.
 */
id: number, query: MassEditQuery, rows: number, params: number, 
/**
 * The params, or what the scope is about, have changed since.
 */
stale: boolean, };

export type MassEditAction = "Edit" | "Delete";

/**
 * What was done with the rows found. They have to be found again before anything else is.
 */
export type MassEditApplied = { action: MassEditAction, 
/**
 * Fields that were changed, or rows that were deleted.
 */
count: number, };

export type MassEditApply = { view: number, 
/**
 * The id of the plan that the user sees. Another one can have been made since.
 */
plan: number, };

export type MassEditComparison = "Equals" | "NotEquals" | "Contains" | "AtLeast" | "AtMost" | "Between";

/**
 * A row has to meet it to be found. Without a field it isn't there yet.
 */
export type MassEditCondition = { 
/**
 * `ID`, `Name` or an internal name.
 */
field: string, comparison: MassEditComparison, value: string, value2: string, };

export type MassEditDelete = { view: number, 
/**
 * The id of the rows found that the user sees. Others can have been found since.
 */
found: number, };

export type MassEditField = { 
/**
 * Its internal name.
 */
field: string, 
/**
 * With its other name, and how many have it when not all do.
 */
label: string, kind: MassEditFieldKind, 
/**
 * As .NET calls it.
 */
typeName: string, };

export type MassEditFieldKind = "Number" | "Text" | "Unsupported";

export type MassEditFields = { fields: Array<MassEditField>, 
/**
 * What can change each kind. The first is the default.
 */
operators: Array<[MassEditFieldKind, Array<MassEditOperator>]>, };

export type MassEditFieldsIn = { view: number, of: MassEditFieldsOf, };

/**
 * Whose fields to give.
 */
export type MassEditFieldsOf = { "kind": "Scope", scope: MassEditScope, params: Array<string>, } | { "kind": "Found" };

/**
 * What a row must be to be found. What is empty matches everything.
 */
export type MassEditFilter = { 
/**
 * `10, 20, 100-199`
 */
ids: string, name: string, exactName: boolean, 
/**
 * Only rows that differ from the game's.
 */
modifiedOnly: boolean, conditions: Array<MassEditCondition>, };

export type MassEditFind = { view: number, query: MassEditQuery, };

export type MassEditOperator = "Set" | "Add" | "Subtract" | "MultiplyBy" | "DivideBy" | "AtLeast" | "AtMost" | "Round" | "SetRandom" | "SetRandomInteger" | "CopyField" | "Prefix" | "Suffix" | "Replace";

/**
 * Where to look, and for what.
 */
export type MassEditQuery = { scope: MassEditScope, 
/**
 * The names for `ChosenParams`.
 */
params: Array<string>, filter: MassEditFilter, };

export type MassEditScope = "SelectedRows" | "ActiveParam" | "ChosenParams" | "AllParams";

export type MassEditShown = { view: number, 
/**
 * Of the list of the rows found.
 */
search: string, exact: boolean, };

/**
 * Changes that can't be made, for one reason.
 */
export type MassEditSkips = { reason: string, count: number, };

/**
 * One change to every row that was found.
 */
export type MassEditStep = { field: string, operator: MassEditOperator, value: string, 
/**
 * Of the operators that take two.
 */
value2: string, };

export type MassEditSteps = { view: number, 
/**
 * Those that aren't filled in yet are left out.
 */
steps: Array<MassEditStep>, };

export type PlannedChanges = { 
/**
 * Another one each time.
 */
id: number, 
/**
 * Those that it was made with, also the ones that weren't filled in.
 */
steps: Array<MassEditStep>, changes: number, rows: number, params: number, unchanged: number, skipped: number, skips: Array<MassEditSkips>, };

export type SaveScript = { 
/**
 * Of a new file, without the extension.
 */
name: string, text: string, };

export type Script = { 
/**
 * As in the list. Those of the project have a `Project: ` before it.
 */
name: string, 
/**
 * The name of its file, without the extension.
 */
file: string, 
/**
 * Ready to run.
 */
text: string, };

export type StructuredOf = { view: number, };

/**
 * Changes with every `view-changed` of the view and every `doc-changed`.
 */
export type StructuredState = { 
/**
 * The param that the view shows.
 */
param: string | null, 
/**
 * How many of its rows are selected.
 */
selected: number, 
/**
 * Why the last search found nothing.
 */
problem: string | null, found: FoundRows | null, plan: PlannedChanges | null, applied: MassEditApplied | null, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'param/scripts/list': 'task',
  'param/scripts/save': 'task',
  'param/scripts/folder': 'task',
  'param/structured/params': 'query',
  'param/structured/fields': 'query',
  'param/structured/state': 'query',
  'param/structured/shown': 'query',
  'param/structured/find': 'edit',
  'param/structured/clear': 'edit',
  'param/structured/plan': 'edit',
  'param/structured/apply': 'edit',
  'param/structured/delete': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'param/structured/params': { args: null; result: Array<string> }
    'param/structured/fields': { args: MassEditFieldsIn; result: MassEditFields }
    'param/structured/state': { args: StructuredOf; result: StructuredState }
    'param/structured/shown': { args: MassEditShown; result: number }
    'param/structured/find': { args: MassEditFind; result: StructuredState }
    'param/structured/clear': { args: StructuredOf; result: null }
    'param/structured/plan': { args: MassEditSteps; result: StructuredState }
    'param/structured/apply': { args: MassEditApply; result: StructuredState }
    'param/structured/delete': { args: MassEditDelete; result: StructuredState }
  }
  interface ProjectTasks {
    'param/scripts/list': { args: null; result: Array<Script> }
    'param/scripts/save': { args: SaveScript; result: string }
    'param/scripts/folder': { args: null; result: string }
  }
}
