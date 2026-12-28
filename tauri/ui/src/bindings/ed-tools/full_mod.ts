// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type AnalyseFullMod = { sources: Array<string>, options: FullModOptions, };

export type BuildFullMod = { id: number, folder: string, report: boolean, };

export type FullModAction = "Copy" | "Identical" | "Conflict" | "Regulation" | "Binder" | "Gparam" | "Esd" | "Emevd";

export type FullModBinder = { added: number, identical: number, nested: number, materials: number, gparams: number, events: number, effects: number, renumbered: number, scripts: number, };

export type FullModChoice = { problem: FullModProblem, resolution: ParamResolution, };

export type FullModFile = { relative: string, action: FullModAction, paths: Array<string>, binder: FullModBinder | null, notes: Array<string>, conflicts: number, };

export type FullModFilter = { text: string, unresolved: boolean, regulation: boolean | null, };

export type FullModKind = "File" | "BinderEntry" | "Material" | "Gparam" | "Emevd" | "Esd" | "TimeAct" | "Effect";

export type FullModManual = "Text" | "Bool" | "Int" | "UInt" | "Float";

export type FullModOptions = { strategy: ParamMergeStrategy, merge_entries: boolean, auto_upgrade: boolean, ignore_metadata: boolean, };

export type FullModProblem = { kind: FullModKind, path: string, source: string, reason: string, existing: string, incoming: string, manual: FullModManual | null, };

export type FullModQuery = { id: number, filter: FullModFilter, first: number, count: number, files: boolean, };

export type FullModResolve = { id: number, scope: FullModScope, resolution: ParamResolution, };

export type FullModRow = { "kind": "Entry", group: number, index: number, relative: string, earlier: string, choice: FullModChoice, } | { "kind": "Regulation", group: number, index: number, conflict: ParamMergeConflict, resolved: boolean, superseded: boolean, };

export type FullModScope = { "kind": "One", group: number, index: number, } | { "kind": "Matches", filter: FullModFilter, };

export type FullModState = { id: number, suggestion: string, summary: FullModSummary, stale: boolean, filtered: number, rows: Array<FullModRow>, files: Array<FullModFile>, };

export type FullModSummary = { scanned: number, ignored: number, copy: number, identical: number, conflict: number, regulation: number, binder: number, gparam: number, esd: number, emevd: number, conflicts: number, unresolved: number, warnings: number, };

export type ParamCandidate = { sources: Array<string>, value: string, deleted: boolean, };

export type ParamConflictKind = "FieldValue" | "RowState" | "RowGroup";

export type ParamMergeConflict = { kind: ParamConflictKind, param: string, id: number, index: number, rowName: string, field: string, vanilla: string | null, candidates: Array<ParamCandidate>, resolution: ParamResolution, parent: number | null, };

export type ParamMergeStrategy = "StopOnConflict" | "PreferFirst" | "PreferLast";

export type ParamResolution = { "kind": "Unresolved" } | { "kind": "UseEarlier" } | { "kind": "UseLater" } | { "kind": "Manual", value: string, } | { "kind": "UseSource", index: number, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'project/full-mod/analyse': 'task',
  'project/full-mod/state': 'query',
  'project/full-mod/choose': 'task',
  'project/full-mod/build': 'task',
  'project/full-mod/forget': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'project/full-mod/state': { args: FullModQuery; result: FullModState }
    'project/full-mod/forget': { args: number; result: null }
  }
  interface ProjectTasks {
    'project/full-mod/analyse': { args: AnalyseFullMod; result: number }
    'project/full-mod/choose': { args: FullModResolve; result: number }
    'project/full-mod/build': { args: BuildFullMod; result: string }
  }
}
