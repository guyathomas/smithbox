// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

/**
 * How the input is compared with a value.
 */
export type ModelComparison = "Contains" | "Equals" | "NotEquals" | "Less" | "LessOrEqual" | "Greater" | "GreaterOrEqual" | "Between";

/**
 * A field, and what it has to hold.
 */
export type ModelCondition = { 
/**
 * The path of a field, or part of it. Empty for any field.
 */
field: string, comparison: ModelComparison, value: string, value2: string, };

/**
 * A field that some of the matches have.
 */
export type ModelEditableField = { path: string, 
/**
 * `Int32`
 */
type: string, kind: ModelFieldKind, 
/**
 * How many of the matches have it.
 */
count: number, operators: Array<ModelStepOperator>, 
/**
 * The names of an enum.
 */
options: Array<string>, };

/**
 * The kinds of fields, which decide what a step can do with them.
 */
export type ModelFieldKind = "Number" | "Bool" | "Enum" | "Vector" | "Text" | "Colour";

/**
 * What can be found in a model.
 */
export type ModelFoundKind = "Header" | "Dummy" | "Material" | "Node" | "Mesh";

/**
 * The lists of files with models. A file is in the first one that has it.
 */
export type ModelList = "mapPieces" | "characters" | "assets" | "parts" | "collisions";

export type ModelMassEditAction = "Edit" | "Delete";

export type ModelMassEditApplied = { action: ModelMassEditAction, count: number, 
/**
 * How many were left out, because they were changed or deleted since they were found.
 */
stale: number, 
/**
 * How many were left out for one of the reasons.
 */
skipped: number, reasons: Array<string>, 
/**
 * How many models that no view shows were changed. They are unsaved, and there is no undo for them.
 */
unloaded: number, };

export type ModelMassEditApply = { view: number, 
/**
 * The id of the plan that the user sees. Another one can have been made since.
 */
plan: number, };

export type ModelMassEditDelete = { view: number, 
/**
 * The id of what the user sees. Something else can have been found since.
 */
found: number, };

export type ModelMassEditFind = { view: number, query: ModelMassEditQuery, };

export type ModelMassEditFound = { 
/**
 * For the list `model/mass-edit/matches`.
 */
id: number, query: ModelMassEditQuery, matches: number, models: number, 
/**
 * Whether some are in models that no view shows.
 */
unloaded: boolean, 
/**
 * Whether the view shows or has selected something else now of what the scope is about.
 */
stale: boolean, fields: Array<ModelEditableField>, };

export type ModelMassEditOf = { view: number, };

export type ModelMassEditPlan = { view: number, 
/**
 * Those with a field.
 */
steps: Array<ModelMassEditStep>, };

/**
 * The inputs of Mass Edit.
 */
export type ModelMassEditQuery = { scope: ModelScope, 
/**
 * For all models: the only list to look in.
 */
list: ModelList | null, 
/**
 * Only for scopes with several models.
 */
model: string, 
/**
 * `None` for any. Then the text can also be the name of a kind.
 */
kind: ModelFoundKind | null, object: string, 
/**
 * An object has to meet all of them.
 */
conditions: Array<ModelCondition>, exact: boolean, };

export type ModelMassEditShown = { view: number, search: string, exact: boolean, };

export type ModelMassEditSkips = { reason: string, count: number, };

/**
 * What was found last in a view, and what is to happen with it.
 */
export type ModelMassEditState = { found: ModelMassEditFound | null, plan: ModelPlanned | null, 
/**
 * What was done since the last search. What was found is out of date then.
 */
applied: ModelMassEditApplied | null, };

/**
 * Each step goes on with what the one before it left.
 */
export type ModelMassEditStep = { 
/**
 * The path of a field.
 */
field: string, operator: ModelStepOperator, value: string, 
/**
 * What [`Operator::Replace`] puts in.
 */
value2: string, };

export type ModelPlanned = { 
/**
 * For the list `model/mass-edit/changes`.
 */
id: number, steps: Array<ModelMassEditStep>, 
/**
 * How many rows the list has. An object can change in several fields.
 */
changes: number, objects: number, models: number, 
/**
 * How many objects the steps make no difference to.
 */
unchanged: number, 
/**
 * The objects that are left out.
 */
skips: Array<ModelMassEditSkips>, };

/**
 * The inputs of a search.
 */
export type ModelQuery = { 
/**
 * The name of a model or its file, or an alias.
 */
model: string, 
/**
 * The name or the kind of an object.
 */
object: string, 
/**
 * A field, a value, or a field with a value.
 */
field: ModelCondition, 
/**
 * Whole texts, and numbers as numbers.
 */
exact: boolean, };

/**
 * Where to look.
 */
export type ModelScope = "SelectedObjects" | "CurrentModel" | "CurrentFile" | "AllModels";

/**
 * Where a search looks. A view has one of each.
 */
export type ModelSearchMode = "Local" | "Global";

export type ModelSearchOf = { view: number, mode: ModelSearchMode, };

export type ModelSearchShown = { run: number, search: string, exact: boolean, view: number, mode: ModelSearchMode, };

/**
 * The last search of a view.
 */
export type ModelSearchState = { 
/**
 * For the list `model/search`. Each search has another.
 */
run: number, query: ModelQuery, scope: ModelScope, list: ModelList | null, listed: number, 
/**
 * Whether there are more than those listed.
 */
more: boolean, 
/**
 * Whether the user stopped it, so that some may be missing.
 */
cancelled: boolean, };

export type ModelStepOperator = "Set" | "Add" | "Subtract" | "MultiplyBy" | "DivideBy" | "AtLeast" | "AtMost" | "Toggle" | "Replace";

export type RunModelSearch = { view: number, mode: ModelSearchMode, 
/**
 * For a local search the model or its file.
 */
scope: ModelScope, 
/**
 * For a global search: the only list to look in.
 */
list: ModelList | null, query: ModelQuery, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'model/search/run': 'task',
  'model/search/state': 'query',
  'model/search/shown': 'query',
  'model/search/clear': 'edit',
  'model/mass-edit/find': 'task',
  'model/mass-edit/state': 'query',
  'model/mass-edit/shown': 'query',
  'model/mass-edit/clear': 'edit',
  'model/mass-edit/plan': 'edit',
  'model/mass-edit/apply': 'task',
  'model/mass-edit/delete': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'model/search/state': { args: ModelSearchOf; result: ModelSearchState | null }
    'model/search/shown': { args: ModelSearchShown; result: number }
    'model/search/clear': { args: ModelSearchOf; result: null }
    'model/mass-edit/state': { args: ModelMassEditOf; result: ModelMassEditState }
    'model/mass-edit/shown': { args: ModelMassEditShown; result: number }
    'model/mass-edit/clear': { args: ModelMassEditOf; result: null }
    'model/mass-edit/plan': { args: ModelMassEditPlan; result: ModelMassEditState }
    'model/mass-edit/delete': { args: ModelMassEditDelete; result: ModelMassEditState }
  }
  interface ProjectTasks {
    'model/search/run': { args: RunModelSearch; result: ModelSearchState | null }
    'model/mass-edit/find': { args: ModelMassEditFind; result: ModelMassEditState }
    'model/mass-edit/apply': { args: ModelMassEditApply; result: ModelMassEditState }
  }
}
