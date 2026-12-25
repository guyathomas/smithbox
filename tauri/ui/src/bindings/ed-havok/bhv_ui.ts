// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { DocId } from '../contract'

/**
 * A place in raw data.
 */
export type BhvAtBytes = { object: number, record: BhvRecordKind, offset: number, };

export type BhvCheck = { scope: BhvScope, 
/**
 * Reads the time acts of each character, which takes long for the player.
 */
withTae: boolean, };

export type BhvCounts = { states: number, transitions: number, conditions: number, animations: number, };

/**
 * What the user is asked before a state or an animation record is deleted.
 */
export type BhvDelete = { 
/**
 * The question with these numbers. `BHV_Delete_Unknown_Refs` is shown below it.
 */
message: string, 
/**
 * The number of `slots` isn't 0: nobody knows whether the game accepts -1 there.
 */
isWarning: boolean, 
/**
 * The transitions to the state, which are removed. 0 for an animation record.
 */
transitions: number, 
/**
 * How many indices in the preamble, or for an animation record in the bodies of states, are set to -1.
 */
slots: number, 
/**
 * How many states or records behind it get an index that is one less.
 */
shifted: number, };

export type BhvGraph = { doc: DocId, 
/**
 * How many states the file has.
 */
count: number, 
/**
 * What is shown: `steps` as it was asked for, or another number when that isn't possible.
 */
steps: number, 
/**
 * Files with more can't be shown whole.
 */
mostStates: number, mostLinks: number, 
/**
 * The index of the selected state.
 */
selected: number | null, states: Array<BhvGraphState>, 
/**
 * From one state to the other, by their index. Those of the selected state aren't in it, as each of its transitions has a link.
 */
links: Array<[number, number]>, 
/**
 * How many states and links there was no room for.
 */
hiddenStates: number, hiddenLinks: number, };

export type BhvGraphState = { object: number, index: number, label: string, id: number, kind: number, 
/**
 * The TAE animation that it plays.
 */
animation: number | null, 
/**
 * How many transitions lead to it.
 */
incoming: number, isInPreamble: boolean, 
/**
 * In the order in which the game tries them.
 */
transitions: Array<BhvGraphTransition>, column: number, row: number, };

export type BhvGraphTransition = { object: number, index: number, target: number, conditions: number, 
/**
 * All there is to say about one of the selected state. Empty for others.
 */
tip: string, };

export type BhvHexKind = "U8" | "S8" | "S16" | "S32" | "F32" | "Bytes";

/**
 * The bytes read as one kind of number. One that would go past the end is left out.
 */
export type BhvHexValue = { kind: BhvHexKind, text: string, };

export type BhvInfo = { 
/**
 * Whether the project has binders with behaviors at all.
 */
hasBinders: boolean, file: BhvShown | null, 
/**
 * The state whose transitions are shown. It stays when an animation is selected.
 */
state: BhvSelected | null, stateLabel: string | null, 
/**
 * How many transitions leave that state.
 */
leaving: number, 
/**
 * What the Properties window shows, and what the Edit menu is for.
 */
target: BhvSelected | null, };

/**
 * Where an object is in its file, by indices. They change with edits, unlike the id of the object.
 */
export type BhvPlace = { "kind": "File" } | { "kind": "State", state: number, } | { "kind": "Transition", state: number, transition: number, } | { "kind": "Condition", state: number, transition: number, condition: number, } | { "kind": "Animation", animation: number, } | { "kind": "StructC", index: number, } | { "kind": "StructD", index: number, } | { "kind": "StructDA", index: number, da: number, };

/**
 * Which raw data of an object it is. Only a state has two.
 */
export type BhvRecordKind = "Preamble" | "StateBody" | "StateData" | "TransitionParams" | "ConditionData" | "Animation" | "StructC" | "StructDA";

/**
 * What the value of a field names.
 */
export type BhvRefKind = "State" | "Animation" | "TaeAnimation" | "ChangeStateMatrixParam" | "SpEffectParam";

/**
 * Something outside of the files that fields name.
 */
export type BhvReference = { kind: BhvRefKind, id: number, };

/**
 * What a tool has to say about a run. The results are in the list `bhv/results`.
 */
export type BhvReport = { run: number, summary: Array<string>, };

/**
 * Which files a tool goes through.
 */
export type BhvScope = "File" | "Binder" | "Modified" | "All";

export type BhvSearch = { scope: BhvScope, searchFor: BhvSearchFor, 
/**
 * The key of the field, for `Field`.
 */
field: string | null, 
/**
 * A number, or hex digits.
 */
text: string, };

export type BhvSearchField = { key: string, label: string, isFloat: boolean, };

export type BhvSearchFor = "Field" | "ConditionType" | "StateId" | "StateKind" | "Bytes";

export type BhvSelected = { 
/**
 * Its id, for edits.
 */
object: number, place: BhvPlace, 
/**
 * Which one it is in its list, and how many there are.
 */
index: number, count: number, 
/**
 * What it is in: the state of a transition, the transition of a condition, and else the file.
 */
parent: number, };

export type BhvSetBytes = { at: BhvAtBytes, kind: BhvHexKind, text: string, };

export type BhvShown = { doc: DocId, name: string, binder: string, isUnsaved: boolean, version: number, counts: BhvCounts, };

export type BhvTool = "Search" | "UsedBy" | "Problems";

/**
 * An edit of the menus. What was made or moved is selected after it.
 */
export type BhvUiEdit = { "kind": "AddState", file: DocId, } | { "kind": "AddAnimation", file: DocId, } | { "kind": "AddTransition", state: number, target: number | null, } | { "kind": "Retarget", transition: number, target: number, } | { "kind": "AddCondition", transition: number, } | { "kind": "Duplicate", object: number, } | { "kind": "Delete", object: number, } | { "kind": "Move", object: number, by: number, };

export type BhvUsedBy = { scope: BhvScope, reference: BhvReference, };

/**
 * Opens or closes a row of one of the trees.
 */
export type OpenBhvRow = { row: number, open: boolean, };

export type ShowBhvGraph = { 
/**
 * How far from the selected state, at most 2. 0 for all states. Null for what suits the file.
 */
steps: number | null, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'bhv/info': 'query',
  'bhv/status-version': 'query',
  'bhv/files/open-all': 'edit',
  'bhv/files/show': 'edit',
  'bhv/follow': 'edit',
  'bhv/hex': 'query',
  'bhv/hex/set': 'edit',
  'bhv/select': 'edit',
  'bhv/delete/question': 'query',
  'bhv/edit': 'edit',
  'bhv/search/fields': 'query',
  'bhv/report': 'query',
  'bhv/used-by/selected': 'query',
  'bhv/search': 'task',
  'bhv/used-by': 'task',
  'bhv/check': 'task',
  'bhv/graph': 'query',
  'bhv/open': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'bhv/info': { args: null; result: BhvInfo }
    'bhv/status-version': { args: null; result: number }
    'bhv/files/open-all': { args: boolean; result: null }
    'bhv/files/show': { args: null; result: null }
    'bhv/follow': { args: number; result: null }
    'bhv/hex': { args: BhvAtBytes; result: Array<BhvHexValue> }
    'bhv/hex/set': { args: BhvSetBytes; result: null }
    'bhv/select': { args: number; result: null }
    'bhv/delete/question': { args: number; result: BhvDelete | null }
    'bhv/edit': { args: BhvUiEdit; result: null }
    'bhv/search/fields': { args: null; result: Array<BhvSearchField> }
    'bhv/report': { args: BhvTool; result: BhvReport | null }
    'bhv/used-by/selected': { args: null; result: BhvReference | null }
    'bhv/graph': { args: ShowBhvGraph; result: BhvGraph | null }
    'bhv/open': { args: OpenBhvRow; result: null }
  }
  interface ProjectTasks {
    'bhv/search': { args: BhvSearch; result: BhvReport }
    'bhv/used-by': { args: BhvUsedBy; result: BhvReport }
    'bhv/check': { args: BhvCheck; result: BhvReport }
  }
}
