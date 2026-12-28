// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type AnalyseParams = { "kind": "Deltas", patches: Array<string>, strategy: ParamMergeStrategy, } | { "kind": "Direct", sources: Array<DirectMergeSource>, includeProject: boolean, autoUpgrade: boolean, strategy: ParamMergeStrategy, };

export type DirectMergeConfig = { sources: Array<DirectMergeSource>, output: string, };

export type DirectMergeSource = { "kind": "Project", guid: string, } | { "kind": "File", path: string, };

export type ExportParamMerge = { id: number, 
/**
 * A regulation file path or a patch name in the user's delta folder.
 */
name: string, regulation: boolean, overwrite: boolean, review: number | null, };

/**
 * What an import has changed.
 */
export type ImportCounts = { params: number, changed: number, added: number, deleted: number, };

export type ParamCandidate = { sources: Array<string>, value: string, deleted: boolean, };

export type ParamConflictKind = "FieldValue" | "RowState" | "RowGroup";

export type ParamExportReview = { id: number, question: string | null, };

export type ParamMergeCompatibility = "Compatible" | "OtherGame" | "OtherVersion";

export type ParamMergeConflict = { kind: ParamConflictKind, param: string, id: number, index: number, rowName: string, field: string, vanilla: string | null, candidates: Array<ParamCandidate>, resolution: ParamResolution, parent: number | null, };

export type ParamMergePatch = { name: string, version: string, compatibility: ParamMergeCompatibility, };

export type ParamMergePlan = { id: number, };

export type ParamMergeProject = { guid: string, name: string, };

export type ParamMergeQuery = { id: number, search: string, unresolved: boolean, first: number, count: number, };

export type ParamMergeRow = { index: number, conflict: ParamMergeConflict, fieldName: string, resolved: boolean, superseded: boolean, };

export type ParamMergeSourceInfo = { name: string, originalVersion: string, upgraded: boolean, params: number, changed: number, };

export type ParamMergeSources = { patches: Array<ParamMergePatch>, projects: Array<ParamMergeProject>, filesSupported: boolean, sources: Array<DirectMergeSource>, output: string, };

export type ParamMergeState = { summary: ParamMergeSummary, strategy: ParamMergeStrategy, conflicts: number, unresolved: number, filtered: number, stale: boolean, sources: Array<ParamMergeSourceInfo>, warnings: Array<string>, rows: Array<ParamMergeRow>, };

export type ParamMergeStrategy = "StopOnConflict" | "PreferFirst" | "PreferLast";

export type ParamMergeSummary = { sources: number, safeRows: number, safeFields: number, identicalFields: number, safeGroups: number, identicalGroups: number, };

export type ParamResolution = { "kind": "Unresolved" } | { "kind": "UseEarlier" } | { "kind": "UseLater" } | { "kind": "Manual", value: string, } | { "kind": "UseSource", index: number, };

export type ParamResolve = { id: number, index: number, resolution: ParamResolution, };

export type ParamStrategyOf = { id: number, strategy: ParamMergeStrategy, };

export type ReviewParamExport = { id: number, name: string, regulation: boolean, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'param/merge/sources': 'task',
  'param/merge/configure': 'edit',
  'param/merge/analyse': 'task',
  'param/merge/state': 'query',
  'param/merge/choose': 'edit',
  'param/merge/strategy': 'edit',
  'param/merge/clear': 'edit',
  'param/merge/import': 'task',
  'param/merge/review-export': 'task',
  'param/merge/export': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'param/merge/configure': { args: DirectMergeConfig; result: null }
    'param/merge/state': { args: ParamMergeQuery; result: ParamMergeState }
    'param/merge/choose': { args: ParamResolve; result: null }
    'param/merge/strategy': { args: ParamStrategyOf; result: null }
    'param/merge/clear': { args: ParamMergePlan; result: null }
  }
  interface ProjectTasks {
    'param/merge/sources': { args: null; result: ParamMergeSources }
    'param/merge/analyse': { args: AnalyseParams; result: number }
    'param/merge/import': { args: ParamMergePlan; result: ImportCounts }
    'param/merge/review-export': { args: ReviewParamExport; result: ParamExportReview }
    'param/merge/export': { args: ExportParamMerge; result: null }
  }
}
