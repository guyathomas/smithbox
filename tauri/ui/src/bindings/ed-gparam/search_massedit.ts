// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

/**
 * How the input is compared with a value.
 */
export type GparamComparison = "Contains" | "Equals" | "NotEquals" | "Less" | "LessOrEqual" | "Greater" | "GreaterOrEqual" | "Between";

export type GparamCondition = { part: GparamRowPart, comparison: GparamComparison, value: string, value2: string, };

/**
 * What is found. The levels above only narrow it down.
 */
export type GparamLevel = "File" | "Group" | "Field" | "Value";

export type GparamMassEditAction = "Edit" | "Delete" | "Duplicate";

export type GparamMassEditApplied = { action: GparamMassEditAction, count: number, 
/**
 * How many were left out, because they were changed or deleted since they were found.
 */
stale: number, };

export type GparamMassEditApply = { view: number, 
/**
 * The id of the plan that the user sees. Another one can have been made since.
 */
plan: number, };

export type GparamMassEditDelete = { view: number, 
/**
 * The id of what the user sees. Something else can have been found since.
 */
found: number, };

export type GparamMassEditFind = { view: number, query: GparamMassEditQuery, };

export type GparamMassEditFound = { 
/**
 * For the list `gparam/mass-edit/matches`.
 */
id: number, query: GparamMassEditQuery, matches: number, 
/**
 * How many fields the values are in.
 */
fields: number, files: number, 
/**
 * Whether something else is selected now of what the scope is about.
 */
stale: boolean, 
/**
 * What the value can be set to, when all fields have the same choice. Null to type it.
 */
choices: Array<GparamValueChoice> | null, };

export type GparamMassEditOf = { view: number, };

export type GparamMassEditPlan = { view: number, edit: GparamPlannedEdit, };

/**
 * The inputs of Mass Edit. What the scope already says is left out: the page doesn't show those inputs.
 */
export type GparamMassEditQuery = { target: GparamMassEditTarget, scope: GparamScope, file: string, group: string, field: string, 
/**
 * Only for values, which have to meet all of them.
 */
conditions: Array<GparamCondition>, exact: boolean, };

export type GparamMassEditShown = { view: number, 
/**
 * Of the list of what was found.
 */
search: string, exact: boolean, };

export type GparamMassEditSkips = { reason: string, count: number, };

/**
 * What was found last in a view, and what is to happen with it.
 */
export type GparamMassEditState = { found: GparamMassEditFound | null, plan: GparamPlanned | null, 
/**
 * What was done since the last search. What was found is out of date then.
 */
applied: GparamMassEditApplied | null, };

/**
 * Each step goes on with what the one before it left.
 */
export type GparamMassEditStep = { field: GparamStepField, operator: GparamStepOperator, value: string, };

/**
 * What Mass Edit acts on.
 */
export type GparamMassEditTarget = "Values" | "Fields" | "Groups";

export type GparamPlanned = { 
/**
 * For the list `gparam/mass-edit/changes`.
 */
id: number, edit: GparamPlannedEdit, 
/**
 * Why it can't be done.
 */
problem: string | null, 
/**
 * How many rows the list has. A value can change in several ways.
 */
changes: number, values: number, fields: number, 
/**
 * How many values the steps make no difference to.
 */
unchanged: number, 
/**
 * How many copies get another ID, because the one with the offset is taken.
 */
moved: number, 
/**
 * The values that are left out.
 */
skips: Array<GparamMassEditSkips>, };

/**
 * What to do with the values that were found.
 */
export type GparamPlannedEdit = { "kind": "Edit", steps: Array<GparamMassEditStep>, } | { "kind": "Duplicate", 
/**
 * What the copies have added to their IDs. A whole number.
 */
offset: string, };

/**
 * The inputs of a search. The deepest one that is given decides what is found.
 */
export type GparamQuery = { 
/**
 * Only for a search in all files.
 */
file: string, group: string, field: string, value: GparamCondition, 
/**
 * Whole texts, and numbers as numbers.
 */
exact: boolean, };

/**
 * The part of a value's row that is compared.
 */
export type GparamRowPart = "Value" | "ID" | "TimeOfDay";

/**
 * What the view shows of what is searched.
 */
export type GparamScope = "SelectedValues" | "SelectedField" | "SelectedGroup" | "SelectedFile" | "AllFiles";

/**
 * Where a search looks. A view has one of each.
 */
export type GparamSearchMode = "Local" | "Global";

export type GparamSearchOf = { view: number, mode: GparamSearchMode, };

export type GparamSearchShown = { run: number, search: string, exact: boolean, 
/**
 * Only the first result of each value.
 */
unique: boolean, view: number, mode: GparamSearchMode, };

/**
 * The last search of a view.
 */
export type GparamSearchState = { 
/**
 * For the list `gparam/search`. Each search has another.
 */
run: number, query: GparamQuery, scope: GparamScope, 
/**
 * What was found.
 */
level: GparamLevel, listed: number, 
/**
 * Whether there are more than those listed.
 */
more: boolean, 
/**
 * Whether the user stopped it, so that some may be missing.
 */
cancelled: boolean, };

/**
 * The part of a row that a step changes.
 */
export type GparamStepField = "Value" | "Component1" | "Component2" | "Component3" | "Component4" | "ID" | "TimeOfDay";

export type GparamStepOperator = "Set" | "Add" | "Subtract" | "MultiplyBy" | "DivideBy" | "AtLeast" | "AtMost" | "Toggle";

export type GparamValueChoice = { label: string, value: string, };

export type RunGparamSearch = { view: number, mode: GparamSearchMode, 
/**
 * For a local search the selected file, group or field.
 */
scope: GparamScope, query: GparamQuery, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'gparam/search/run': 'task',
  'gparam/search/state': 'query',
  'gparam/search/shown': 'query',
  'gparam/search/clear': 'edit',
  'gparam/mass-edit/find': 'task',
  'gparam/mass-edit/state': 'query',
  'gparam/mass-edit/shown': 'query',
  'gparam/mass-edit/clear': 'edit',
  'gparam/mass-edit/plan': 'edit',
  'gparam/mass-edit/apply': 'task',
  'gparam/mass-edit/delete': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'gparam/search/state': { args: GparamSearchOf; result: GparamSearchState | null }
    'gparam/search/shown': { args: GparamSearchShown; result: number }
    'gparam/search/clear': { args: GparamSearchOf; result: null }
    'gparam/mass-edit/state': { args: GparamMassEditOf; result: GparamMassEditState }
    'gparam/mass-edit/shown': { args: GparamMassEditShown; result: number }
    'gparam/mass-edit/clear': { args: GparamMassEditOf; result: null }
    'gparam/mass-edit/plan': { args: GparamMassEditPlan; result: GparamMassEditState }
  }
  interface ProjectTasks {
    'gparam/search/run': { args: RunGparamSearch; result: GparamSearchState | null }
    'gparam/mass-edit/find': { args: GparamMassEditFind; result: GparamMassEditState }
    'gparam/mass-edit/apply': { args: GparamMassEditApply; result: GparamMassEditState }
    'gparam/mass-edit/delete': { args: GparamMassEditDelete; result: GparamMassEditState }
  }
}
