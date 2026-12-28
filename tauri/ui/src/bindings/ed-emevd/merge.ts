// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type AddMergeFiles = { view: number, run: number, paths: Array<string>, };

export type AnalyseEditorMerge = { view: number, from: MergeFrom, conflicts: MergeConflicts, removals: boolean, 
/**
 * The Material Editor allows additions to be unticked as well.
 */
additions: boolean, 
/**
 * Include associated clips in a Time Act merge.
 */
clips: boolean, };

export type AppliedEditorMerge = { messages: Array<string>, };

export type ChangeMergeFile = { key: string, value: string, view: number, run: number, group: number, };

/**
 * `<editor>/merge/choose`
 */
export type ChooseMerge = { view: number, run: number, 
/**
 * Null for all conflicts.
 */
items: Array<number> | null, choice: MergeChoice, };

export type EditorMergeNewId = { view: number, run: number, item: number, value: string, };

export type EditorMergeState = { extras: Array<string>, run: number, summary: string, notices: Array<MergeNotice>, groups: Array<MergeGroup>, 
/**
 * Conflicts in ticked files that nothing was chosen for. It can't be applied before that.
 */
unresolved: number, };

export type EditorMergeView = { view: number, };

/**
 * `<editor>/merge/include`: ticks or unticks a file.
 */
export type IncludeMerge = { view: number, run: number, group: number, included: boolean, };

/**
 * What comes of an item. All but conflicts have a tick, which stands for `Theirs`.
 */
export type MergeChoice = "Unresolved" | "Mine" | "Theirs";

/**
 * What a conflict is at first. The settings `…_Merge_Conflict_Mode` have it as a number, in this order.
 */
export type MergeConflicts = "KeepMine" | "TakeTheirs" | "AskEach";

export type MergeCounts = { added: number, changed: number, conflicts: number, unresolved: number, removed: number, };

export type MergeFileControl = { key: string, label: string, value: string, 
/**
 * Stored value and displayed text.
 */
options: Array<[string, string]>, };

export type MergeFileDetails = { controls: Array<MergeFileControl>, notices: Array<MergeNotice>, 
/**
 * Read-only differences inside an item that must be decided as a whole.
 */
comparisons: Array<[string, [string | null, string | null, string | null]]>, };

export type MergeFileRequest = { view: number, run: number, group: number, };

/**
 * Where the other side is read from.
 */
export type MergeFrom = { "kind": "Project", guid: string, } | { "kind": "Folder", path: string, } | { "kind": "File", path: string, };

export type MergeGroup = { id: number, label: string, included: boolean, counts: MergeCounts, };

/**
 * A line above the plan, with more about it when the mouse is there.
 */
export type MergeNotice = { text: string, details: string, };

/**
 * For `<editor>/merge/apply`: the analysis that is applied.
 */
export type OfMerge = { view: number, run: number, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'emevd/merge/analyse': 'task',
  'emevd/merge/state': 'query',
  'emevd/merge/choose': 'edit',
  'emevd/merge/include': 'edit',
  'emevd/merge/clear': 'edit',
  'emevd/merge/apply': 'task',
  'emevd/merge/new-id': 'edit',
  'emevd/merge/add-files': 'task',
  'emevd/merge/details': 'query',
  'emevd/merge/option': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'emevd/merge/state': { args: EditorMergeView; result: EditorMergeState | null }
    'emevd/merge/choose': { args: ChooseMerge; result: null }
    'emevd/merge/include': { args: IncludeMerge; result: null }
    'emevd/merge/clear': { args: EditorMergeView; result: null }
    'emevd/merge/new-id': { args: EditorMergeNewId; result: null }
    'emevd/merge/details': { args: MergeFileRequest; result: MergeFileDetails }
    'emevd/merge/option': { args: ChangeMergeFile; result: null }
  }
  interface ProjectTasks {
    'emevd/merge/analyse': { args: AnalyseEditorMerge; result: null }
    'emevd/merge/apply': { args: OfMerge; result: AppliedEditorMerge }
    'emevd/merge/add-files': { args: AddMergeFiles; result: AppliedEditorMerge }
  }
}
