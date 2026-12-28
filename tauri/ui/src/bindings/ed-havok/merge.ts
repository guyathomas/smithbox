// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type BehaviorMergeChoice = "Default" | "Ours" | "Theirs";

export type BehaviorMergeCount = { group: BehaviorMergeKind, count: number, chosen: number, };

export type BehaviorMergeFile = { path: string, };

export type BehaviorMergeInput = { path: string, entry: string, };

export type BehaviorMergeKind = "Add" | "Field" | "Conflict" | "Insert" | "Restore" | "Remove" | "Reorder";

export type BehaviorMergePick = { review: BehaviorMergeRun, scope: BehaviorMergeScope, choice: BehaviorMergeChoice, };

export type BehaviorMergeResult = { applied: number, problems: Array<string>, notes: Array<string>, };

export type BehaviorMergeReview = { id: BehaviorMergeRun, input: BehaviorMergeSource, stale: boolean, strategy: BehaviorMergeChoice, actions: number, chosen: number, conflicts: number, unresolved: number, groups: Array<BehaviorMergeCount>, notes: Array<string>, };

export type BehaviorMergeRun = { view: number, run: number, revision: number, };

export type BehaviorMergeScope = { "kind": "Strategy" } | { "kind": "Owner", row: number, } | { "kind": "Field", row: number, } | { "kind": "All", group: BehaviorMergeKind, };

export type BehaviorMergeSource = { view: number, source: BehaviorMergeInput, base: BehaviorMergeInput | null, };

export type BehaviorMergeState = { file: string, original: boolean | null, unsaved: boolean, review: BehaviorMergeReview | null, };

export type OfBehaviorView = { view: number, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'behavior/merge/state': 'query',
  'behavior/merge/files': 'task',
  'behavior/merge/analyse': 'task',
  'behavior/merge/choose': 'edit',
  'behavior/merge/forget': 'edit',
  'behavior/merge/apply': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'behavior/merge/state': { args: OfBehaviorView; result: BehaviorMergeState | null }
    'behavior/merge/choose': { args: BehaviorMergePick; result: BehaviorMergeReview }
    'behavior/merge/forget': { args: OfBehaviorView; result: null }
  }
  interface ProjectTasks {
    'behavior/merge/files': { args: BehaviorMergeFile; result: Array<string> }
    'behavior/merge/analyse': { args: BehaviorMergeSource; result: BehaviorMergeReview }
    'behavior/merge/apply': { args: BehaviorMergeRun; result: BehaviorMergeResult }
  }
}
