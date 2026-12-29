// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type Apply = { view: number, search: number, preview: number, 
/**
 * Exactly the names in the warning the user accepted, empty when all edits are undoable.
 */
write: Array<string>, clearReferences: boolean, };

export type ChangesOf = { view: number, search: number, preview: number, start: number, count: number, skipped: boolean, };

export type FailedMassEditMap = { map: string, error: string, };

export type Find = { view: number, global: boolean, selectedMap: boolean, query: MapQuery, 
/**
 * Zero returns all matches.
 */
limit: number, };

export type Hit = { map: string, category: string, typeName: string, name: string, object: number | null, path: string | null, value: string | null, label: string, };

/**
 * How the input is compared with a value (`MsbQueryComparison`).
 */
export type MapComparison = "Contains" | "Equals" | "NotEquals" | "Less" | "LessOrEqual" | "Greater" | "GreaterOrEqual" | "Between";

/**
 * A condition on the fields of an entry: one of those with the name has to compare with the value
 * (`MsbMassEditCondition`).
 */
export type MapCondition = { field: string, comparison: MapComparison, value: string, value2: string, };

/**
 * A field that some of what was found has.
 */
export type MapEditableField = { path: string, 
/**
 * The name that the community has for it, if it says more than the path.
 */
name: string | null, 
/**
 * No step can change an unsupported one.
 */
kind: MapFieldKind, 
/**
 * `Single`
 */
typeName: string, 
/**
 * How many of those found have it.
 */
count: number, operators: Array<MapStepOperator>, 
/**
 * The names of an enum.
 */
options: Array<string>, };

/**
 * The kinds of value, which decide what a step can do with them (`MsbMassEditFieldKind`).
 */
export type MapFieldKind = "Unsupported" | "Number" | "Vector" | "Bool" | "Enum" | "Text";

export type MapMassEditAction = "Edit" | "Delete";

export type MapMassEditApplied = { action: MapMassEditAction, count: number, 
/**
 * How many were left alone, because they were changed or deleted since they were found.
 */
stale: number, 
/**
 * How many were left alone, because another view has their map.
 */
otherView: number, 
/**
 * How many maps were written that no view has.
 */
written: number, 
/**
 * Those that couldn't be written, and are as they were.
 */
failed: Array<FailedMassEditMap>, 
/**
 * Whether loaded maps were changed, which are kept once they are saved.
 */
unsaved: boolean, 
/**
 * Whether the user stopped it, so that some maps are as they were.
 */
cancelled: boolean, };

export type MapMassEditApply = { view: number, 
/**
 * The id of the plan that the user sees. Another one can have been made since.
 */
plan: number, unloaded: Array<string>, };

export type MapMassEditDelete = { view: number, 
/**
 * The id of what the user sees. Something else can have been found since.
 */
found: number, unloaded: Array<string>, };

/**
 * What a mass edit is to find (`MsbMassEditFilter`): entries that meet all conditions. The matches keep their fields
 * for [`plan`](super::plan()).
 */
export type MapMassEditFilter = { map: string, category: MapQueryCategory, 
/**
 * The kind of entry, such as `Enemy`.
 */
type: string, name: string, conditions: Array<MapCondition>, exact: boolean, ignoreDummies: boolean, };

export type MapMassEditFind = { view: number, scope: MapQueryScope, filter: MapMassEditFilter, };

export type MapMassEditFound = { 
/**
 * For the list `map/mass-edit/matches`.
 */
id: number, scope: MapQueryScope, filter: MapMassEditFilter, matches: number, maps: number, 
/**
 * The maps among them that no view has.
 */
unloaded: Array<string>, 
/**
 * Whether other objects are selected now than those that were looked through.
 */
stale: boolean, fields: Array<MapEditableField>, 
/**
 * The maps that couldn't be read.
 */
failed: Array<string>, };

export type MapMassEditPlan = { view: number, 
/**
 * Those with a field.
 */
steps: Array<MapMassEditStep>, };

export type MapMassEditShown = { view: number, search: string, exact: boolean, };

/**
 * What was found last in a view, and what is to happen with it.
 */
export type MapMassEditState = { found: MapMassEditFound | null, plan: MapPlanned | null, 
/**
 * What was done since the last search. What was found is out of date then.
 */
applied: MapMassEditApplied | null, };

/**
 * One step of an edit: an operator with its value on a field (`MsbMassEditStep`).
 */
export type MapMassEditStep = { 
/**
 * The path of the field. A step without one does nothing.
 */
field: string, operator: MapStepOperator, value: string, 
/**
 * The other end of a random range, or what [`Operator::Replace`] puts in place of the value.
 */
value2: string, };

/**
 * The fields of the first selected object, to pick one for a search.
 */
export type MapPickFields = { object: string, 
/**
 * `Enemy`
 */
typeName: string, fields: Array<MapPickableField>, };

export type MapPickableField = { path: string, 
/**
 * The name that the community has for it.
 */
name: string | null, value: string, };

export type MapPlanned = { 
/**
 * For the lists `map/mass-edit/changes` and `map/mass-edit/skips`.
 */
id: number, steps: Array<MapMassEditStep>, 
/**
 * How many rows the list has. An object can change in several fields.
 */
changes: number, objects: number, maps: number, 
/**
 * How many objects the steps make no difference to.
 */
unchanged: number, 
/**
 * The objects that are left alone.
 */
skips: Array<MapSkips>, 
/**
 * The maps among them that no view has. They are written right away.
 */
unloaded: Array<string>, };

/**
 * The inputs of the map search (`MsbQuery`). With a field or a value it finds the fields that match, and otherwise
 * entries.
 */
export type MapQuery = { map: string, category: MapQueryCategory, 
/**
 * The kind of entry, such as `Enemy`.
 */
type: string, 
/**
 * The name of the entry, or the alias of its model.
 */
name: string, field: string, value: string, comparison: MapComparison, 
/**
 * The other end for [`Comparison::Between`].
 */
value2: string, 
/**
 * Names have to be the same as the input instead of containing it.
 */
exact: boolean, 
/**
 * Leaves out the parts that the game doesn't load, such as `DummyEnemy`.
 */
ignoreDummies: boolean, };

/**
 * Which of a map's lists to go through (`MsbQueryCategory`).
 */
export type MapQueryCategory = "All" | "Parts" | "Regions" | "Events";

export type MapQueryOfScope = { view: number, scope: MapQueryScope, };

export type MapQueryOfView = { view: number, };

/**
 * Which maps, from the fewest to all (`MsbMassEditScope`).
 */
export type MapQueryScope = "SelectedObjects" | "SelectedMap" | "LoadedMaps" | "AllMaps";

/**
 * Where a search looks. A view has one of each.
 */
export type MapSearchMode = "Local" | "Global";

export type MapSearchOf = { view: number, mode: MapSearchMode, };

export type MapSearchShown = { run: number, search: string, exact: boolean, view: number, mode: MapSearchMode, };

/**
 * The last search of a view.
 */
export type MapSearchState = { 
/**
 * For the list `map/search`. Each search has another.
 */
run: number, query: MapQuery, scope: MapQueryScope, listed: number, 
/**
 * Whether there are more than those listed.
 */
more: boolean, 
/**
 * Whether the user stopped it, so that some may be missing.
 */
cancelled: boolean, 
/**
 * The maps that couldn't be read.
 */
failed: Array<string>, };

export type MapSkips = { reason: string, count: number, };

/**
 * What a step does with a value (`MsbMassEditOperator`).
 */
export type MapStepOperator = "Set" | "Add" | "Subtract" | "MultiplyBy" | "DivideBy" | "AtLeast" | "AtMost" | "SetRandom" | "AddRandom" | "Toggle" | "Prefix" | "Suffix" | "Replace";

export type MassChange = { map: string, label: string, path: string, old: string, new: string, reason: string, };

export type MassField = { path: string, label: string, kind: string, count: number, operators: Array<MapStepOperator>, };

export type MassFind = { view: number, scope: MassScope, filter: MapMassEditFilter, };

export type MassMatches = { search: number, count: number, fields: Array<MassField>, failed: Array<string>, };

export type MassPreview = { preview: number, changed: number, unchanged: number, changes: number, skipped: number, unopened: Array<string>, maps: number, };

export type MassResult = { applied: number, stale: number, otherView: number, written: Array<string>, failed: Array<string>, cancelled: boolean, };

export type MassScope = "SelectedObjects" | "SelectedMap" | "LoadedMaps" | "AllMaps";

export type MassWindow = { count: number, hits: Array<Hit>, };

export type MatchWindow = { view: number, search: number, start: number, count: number, filter: string, };

export type Matches = { hits: Array<Hit>, truncated: boolean, failed: Array<string>, };

export type OfSearch = { view: number, search: number, };

export type PlanEdit = { view: number, search: number, 
/**
 * Null is Delete. An empty array of steps does nothing.
 */
steps: Array<MapMassEditStep> | null, };

export type RunMapSearch = { view: number, mode: MapSearchMode, 
/**
 * For a local search the map that is shown or the loaded ones.
 */
scope: MapQueryScope, query: MapQuery, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'map/mass/find': 'task',
  'map/mass/matches': 'query',
  'map/mass/preview': 'edit',
  'map/mass/changes': 'query',
  'map/mass/apply': 'task',
  'map/mass/clear': 'edit',
  'map/query/find': 'task',
  'map/query/unavailable': 'query',
  'map/query/fields': 'query',
  'map/search/run': 'task',
  'map/search/state': 'query',
  'map/search/shown': 'query',
  'map/search/text': 'query',
  'map/search/clear': 'edit',
  'map/mass-edit/find': 'task',
  'map/mass-edit/state': 'query',
  'map/mass-edit/shown': 'query',
  'map/mass-edit/clear': 'edit',
  'map/mass-edit/plan': 'edit',
  'map/mass-edit/apply': 'task',
  'map/mass-edit/delete': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'map/mass/matches': { args: MatchWindow; result: MassWindow }
    'map/mass/preview': { args: PlanEdit; result: MassPreview }
    'map/mass/changes': { args: ChangesOf; result: Array<MassChange> }
    'map/mass/clear': { args: OfSearch; result: null }
    'map/query/unavailable': { args: MapQueryOfScope; result: string | null }
    'map/query/fields': { args: MapQueryOfView; result: MapPickFields | null }
    'map/search/state': { args: MapSearchOf; result: MapSearchState | null }
    'map/search/shown': { args: MapSearchShown; result: number }
    'map/search/text': { args: MapSearchShown; result: string }
    'map/search/clear': { args: MapSearchOf; result: null }
    'map/mass-edit/state': { args: MapQueryOfView; result: MapMassEditState }
    'map/mass-edit/shown': { args: MapMassEditShown; result: number }
    'map/mass-edit/clear': { args: MapQueryOfView; result: null }
    'map/mass-edit/plan': { args: MapMassEditPlan; result: MapMassEditState }
  }
  interface ProjectTasks {
    'map/mass/find': { args: MassFind; result: MassMatches }
    'map/mass/apply': { args: Apply; result: MassResult }
    'map/query/find': { args: Find; result: Matches }
    'map/search/run': { args: RunMapSearch; result: MapSearchState | null }
    'map/mass-edit/find': { args: MapMassEditFind; result: MapMassEditState }
    'map/mass-edit/apply': { args: MapMassEditApply; result: MapMassEditState }
    'map/mass-edit/delete': { args: MapMassEditDelete; result: MapMassEditState }
  }
}
