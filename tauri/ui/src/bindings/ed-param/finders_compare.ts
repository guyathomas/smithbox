// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { DocId } from '../contract'

export type AvailableProject = { guid: string, name: string, path: string, loaded: boolean, };

export type ChangeFilter = { change: FilterChange, };

/**
 * It changes with `view-changed` for `Filter` and with `projects-changed`.
 */
export type CompareProjects = { 
/**
 * The versions of the regulation, such as `1.16.0.1000`. Null when there is none.
 */
version: string | null, vanilla: string | null, loaded: Array<LoadedProject>, 
/**
 * All others of the same game, also those that are loaded.
 */
available: Array<AvailableProject>, };

/**
 * `rule` is the id of a rule.
 */
export type FilterChange = { "kind": "Enabled", enabled: boolean, } | { "kind": "Mode", mode: MatchMode, } | { "kind": "Add" } | { "kind": "Edit", rule: number, enabled?: boolean, params?: string, rows?: string, } | { "kind": "Move", rule: number, up: boolean, } | { "kind": "Remove", rule: number, } | { "kind": "Clear" };

/**
 * How the lists of rows and params mark those they were asked for, besides what `ListRow::vanilla` says. In a row's text a
 * `Conflict` comes before the filter, and the filter before the colours of a modified or added row (`PushRowDiffColors`).
 * Its background is that of the filter whenever it matches.
 */
export type FilterMarks = { 
/**
 * As in `FilterPanel`, for lists whose search is about the filter or the other projects.
 */
round: number, 
/**
 * Only those with a mark.
 */
rows: Array<RowMark>, 
/**
 * Those of the params with a row that the filter matches.
 */
params: Array<DocId>, };

/**
 * The state of the filter with its counts. It changes with `docs`, and with `view-changed` for `Filter`.
 */
export type FilterPanel = { 
/**
 * Before that, `param/filter/load` has to be called. Then there are no rules, and nothing matches.
 */
loaded: boolean, 
/**
 * What went wrong with the file of the rules, for the user.
 */
problem: string | null, enabled: boolean, mode: MatchMode, 
/**
 * Whether it is on and has a rule that is.
 */
active: boolean, rules: Array<FilterRule>, 
/**
 * How many params have rows that match, and how many rows there are.
 */
params: number, rows: number, 
/**
 * For the list of the results: it is another when the rules or the other projects changed.
 */
round: number, version: number, docs: Array<DocId>, };

export type FilterRule = { id: number, enabled: boolean, 
/**
 * Which params, and which of their modified rows, as in mass edit. Empty for all.
 */
params: string, rows: string, 
/**
 * How many modified rows it matches by itself. 0 while it or the filter is off.
 */
count: number, 
/**
 * Why it failed in the first param where it did. There it matches nothing. With a `count` it may only be that not every
 * param has the field.
 */
error: string | null, 
/**
 * In how many params it failed.
 */
failed: number, };

export type Find = { search: Search, 
/**
 * The names of the params to look in. Empty for all.
 */
targets: Array<string>, };

/**
 * The last search of a finder.
 */
export type FindState = { 
/**
 * For the list `param/find`. Each search has another.
 */
run: number, search: Search, 
/**
 * What was asked for, without the empty ones.
 */
targets: Array<string>, 
/**
 * Those of `targets` that there is no param for.
 */
unknown: Array<string>, 
/**
 * How many params were searched.
 */
params: number, total: number, 
/**
 * How many of `total` were listed. The first ones.
 */
listed: number, 
/**
 * How many of those aren't in the list now, because their rows were deleted. It changes with the project's params.
 */
gone: number, };

export type FindValue = { 
/**
 * A whole number. A text, because it can be larger than the page's numbers.
 */
value: string, 
/**
 * Only the first field of each row.
 */
firstOnly: boolean, targets: Array<string>, };

export type Finder = "FieldNames" | "FieldValues" | "RowNames" | "RowIds" | "ValueSets" | "IdSets";

export type GoToHit = { finder: Finder, 
/**
 * The search the result is from. The answer is null when there was another since.
 */
run: number, 
/**
 * The id that the result has in the list.
 */
hit: number, };

/**
 * Where a result is, now that the active view shows it.
 */
export type HitPlace = { view: number, 
/**
 * The path of the field in the fields panel. Null when the result is a row or a param, or the version of the params
 * doesn't have the field.
 */
field: string | null, };

export type LoadedProject = { 
/**
 * What searches such as `auxprop` call it, too. Not always the project's name, because two can have the same.
 */
name: string, guid: string | null, version: string | null, };

export type MakeReport = { 
/**
 * The guid of the other project, whose params are loaded first when they aren't. Null for the game.
 */
against: string | null, 
/**
 * Name the rows as an import of names would, but only in the report. The names of the other side are for rows that have
 * none here.
 */
importOwnNames: boolean, importOtherNames: boolean, 
/**
 * The names of the params to look at. Empty for all.
 */
targets: Array<string>, };

export type Marks = { 
/**
 * The param that `rows` are of.
 */
param: DocId | null, rows: Array<number>, params: Array<DocId>, };

/**
 * How the rules work together.
 */
export type MatchMode = "Any" | "All";

export type OfFinder = { finder: Finder, };

export type OtherProject = { guid: string, };

/**
 * How a row, by its ID, is in the projects that this one is compared with.
 */
export type OthersMark = "Conflict" | "Changed";

/**
 * The last report. Its lines are the list `param/report`.
 */
export type ReportState = { run: number, 
/**
 * What it is about, as in its first line.
 */
against: string, targets: Array<string>, 
/**
 * Those of `targets` that there is no param for.
 */
unknown: Array<string>, 
/**
 * How many params were compared, and how many of them differ or are missing.
 */
params: number, different: number, lines: number, 
/**
 * What the user has to know, such as that names couldn't be read or that some fields weren't compared.
 */
warnings: Array<string>, };

export type RowMark = { row: number, 
/**
 * The filter matches it.
 */
filter: boolean, others: OthersMark | null, };

/**
 * What to look for. Words are separated by spaces.
 */
export type Search = { "kind": "FieldNames", text: string, 
/**
 * A word has to be a whole part of the name: `isBonus_Weapon` has `is`, `bonus` and `weapon`.
 */
exact: boolean, communityNames: boolean, descriptions: boolean, } | { "kind": "FieldValues", text: string, 
/**
 * From `start` to `end`, instead of `text`. A text field has to be one of the two.
 */
range: boolean, start: string, end: string, 
/**
 * Only the first field of each row.
 */
firstOnly: boolean, } | { "kind": "RowNames", text: string, 
/**
 * Only the row at this place in its param, from 0.
 */
index: number | null, } | { "kind": "RowIds", id: number, index: number | null, } | { "kind": "ValueSets", text: string, } | { "kind": "IdSets", text: string, };

export type UnloadProject = { 
/**
 * The name in the list of loaded ones. Null for all of them.
 */
name: string | null, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'param/find/run': 'task',
  'param/find/value': 'task',
  'param/find/state': 'query',
  'param/find/params': 'query',
  'param/find/clear': 'edit',
  'param/find/go': 'edit',
  'param/filter/load': 'task',
  'param/filter/change': 'task',
  'param/filter/panel': 'query',
  'param/filter/marks': 'query',
  'param/compare/projects': 'query',
  'param/compare/load': 'task',
  'param/compare/unload': 'edit',
  'param/report/make': 'task',
  'param/report/state': 'query',
  'param/report/copy': 'task',
  'param/report/clear': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'param/find/state': { args: OfFinder; result: FindState | null }
    'param/find/params': { args: null; result: Array<string> }
    'param/find/clear': { args: OfFinder; result: null }
    'param/find/go': { args: GoToHit; result: HitPlace | null }
    'param/filter/panel': { args: null; result: FilterPanel }
    'param/filter/marks': { args: Marks; result: FilterMarks }
    'param/compare/projects': { args: null; result: CompareProjects }
    'param/compare/unload': { args: UnloadProject; result: null }
    'param/report/state': { args: null; result: ReportState | null }
    'param/report/clear': { args: null; result: null }
  }
  interface ProjectTasks {
    'param/find/run': { args: Find; result: FindState }
    'param/find/value': { args: FindValue; result: FindState }
    'param/filter/load': { args: null; result: FilterPanel }
    'param/filter/change': { args: ChangeFilter; result: FilterPanel }
    'param/compare/load': { args: OtherProject; result: CompareProjects }
    'param/report/make': { args: MakeReport; result: ReportState }
    'param/report/copy': { args: null; result: null }
  }
}
