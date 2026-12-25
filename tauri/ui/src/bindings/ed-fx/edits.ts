// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { ChangedIds, Changes, DocId, Reveal } from '../contract'

export type CompareFx = { a: FxSide, b: FxSide, };

/**
 * A curve as the interface has it.
 */
export type CurveData = { function: CurveFunction, 
/**
 * 1 to 4.
 */
components: number, repeats: boolean, 
/**
 * The value of Zero, One and Constant.
 */
constant: Array<number> | null, keys: Array<CurveKey>, 
/**
 * Instead of `keys` for ComponentHermite: a list for each component, whose keys have one number.
 */
componentKeys: Array<Array<CurveKey>> | null, };

/**
 * How a curve goes from one key to the next.
 */
export type CurveFunction = "Zero" | "One" | "Constant" | "Stepped" | "Linear" | "Bezier" | "Hermite" | "ComponentHermite";

/**
 * A key of a curve, with a number for each component.
 */
export type CurveKey = { position: number, value: Array<number>, 
/**
 * The first control point of Bezier, the incoming tangent of Hermite.
 */
before: Array<number> | null, 
/**
 * The second control point of Bezier, the outgoing tangent of Hermite.
 */
after: Array<number> | null, };

export type EditFxTree = { view: number, doc: DocId, edit: FxTreeEdit, };

/**
 * A change of an exit of a state. `part` leads to a part of its condition: the indices of the operands to go through,
 * none for the whole.
 */
export type ExitEdit = { "kind": "target", state: number, } | { "kind": "operator", part: Array<number>, operator: string, } | { "kind": "constant", part: Array<number>, value: number, } | { "kind": "argument", part: Array<number>, index: number, unknown: number, } | { "kind": "operand", part: Array<number>, operandType: number, } | { "kind": "externalValue", part: Array<number>, id: number, };

/**
 * A type of action that a state of an older game's effect can get.
 */
export type FxActionChoice = { actionType: number, uses: number, 
/**
 * None for a type that the schema doesn't have.
 */
name: string | null, };

/**
 * What can be pasted, by the names of the effects that it is from.
 */
export type FxClipboard = { 
/**
 * A node, or an action or call of the older games.
 */
item: string | null, 
/**
 * Whether that is one that goes into a state of an older game's effect, and not a node or a call.
 */
isStateAction: boolean, 
/**
 * An action of the newer games.
 */
action: string | null, };

/**
 * A use of an effect outside of the binders with effects.
 */
export type FxExternalUse = { Id: number, 
/**
 * `TAE` or `MSB`.
 */
Kind: string, 
/**
 * The character, asset or map.
 */
Source: string, Label: string, 
/**
 * Opens it. None for what no command finds.
 */
Command: string | null, };

export type FxFavorites = { favorites: Array<number>, 
/**
 * The effects that were opened in this session, the last one first.
 */
recent: Array<number>, };

/**
 * An effect that starts others or is started.
 */
export type FxLink = { id: number, 
/**
 * None if the project has no such effect.
 */
doc: DocId | null, name: string, alias: string, };

/**
 * A label for a node of the tree, and what is wrong with the node.
 */
export type FxNodeInfo = { node: number, summary: string | null, problems: Array<string>, };

export type FxNote = { node: number, text: string, };

/**
 * A field of a param row that has the id of an effect.
 */
export type FxParamUse = { effect: number, param: string, row: number, rowName: string, field: string, 
/**
 * Opens the row.
 */
command: string, };

/**
 * Something wrong with an effect that the project changed.
 */
export type FxProblem = { doc: DocId, effect: number, 
/**
 * The path of the node: `0/2/1`. Empty for the root, or the effect itself.
 */
place: string, text: string, };

/**
 * What the last project check found.
 */
export type FxProjectCheck = { 
/**
 * The number of effects that were looked at.
 */
checked: number, problems: Array<FxProblem>, };

/**
 * What an edit of a Proxy node, or one that makes one, would do.
 */
export type FxProxyInfo = { 
/**
 * The effect that the node starts, if it is a Proxy node.
 */
target: number | null, 
/**
 * Whether that is one of the project's.
 */
exists: boolean, 
/**
 * How many nodes would take its place.
 */
nodes: number, 
/**
 * Why its nodes can't take its place: `root`, `emitter` or `lod`.
 */
refusal: string | null, 
/**
 * What would play differently, for `FX_EffectTree_Proxy_Diff_<code>`: when it is taken in, or else extracted.
 */
differences: Array<string>, 
/**
 * An id that a new effect with the node can have.
 */
freeId: number | null, };

/**
 * For the page: when it was, and how much was found.
 */
export type FxReferenceScan = { 
/**
 * In UTC, as `2025-01-31T12:00:00Z`.
 */
scannedAt: string, sources: number, uses: number, 
/**
 * A time act or map of the project is newer.
 */
isStale: boolean, };

/**
 * A side of a comparison.
 */
export type FxSide = { doc: DocId, 
/**
 * The game's own copy, and not the effect as it is now.
 */
isVanilla: boolean, };

/**
 * One of the places for an action that a config has.
 */
export type FxSlot = { name: string, 
/**
 * The type of the action in it now. 0 if it is empty.
 */
actionType: number, canBeEmpty: boolean, 
/**
 * The types that the game can have here.
 */
choices: Array<FxSlotChoice>, };

export type FxSlotChoice = { actionType: number, name: string, description: string, 
/**
 * The effect whose action is copied. `None` if no effect has one, or before the lookups are there.
 */
example: number | null, };

/**
 * An edit of the tree. What it is about is found by its id, and its kind says what happens.
 */
export type FxTreeEdit = { "kind": "duplicate", item: number, } | { "kind": "delete", item: number, } | { "kind": "move", item: number, step: number, } | { "kind": "reparent", node: number, parent: number, } | { "kind": "addState", near: number | null, } | { "kind": "addExit", state: number, } | { "kind": "addAction", state: number, actionType: number, } | { "kind": "changeType", action: number, index: number, fileType: number, } | { "kind": "useConfig", config: number, state: number, } | { "kind": "setSlot", config: number, slot: number, actionType: number | null, } | { "kind": "pasteAfter", item: number, } | { "kind": "pasteChild", node: number, } | { "kind": "pasteOver", action: number, } | { "kind": "addTemplate", node: number, name: string, } | { "kind": "inlineProxy", node: number, } | { "kind": "extract", node: number, id: number, };

export type FxTreeEdited = { changes: Changes, 
/**
 * What to select now.
 */
select: number | null, };

export type FxUsedBy = { 
/**
 * Before that only open effects are known to start others.
 */
isScanned: boolean, starts: Array<FxLink>, startedBy: Array<FxLink>, resources: Array<string>, 
/**
 * None while the params aren't loaded.
 */
params: Array<FxParamUse> | null, };

export type FxValueDifference = { 
/**
 * `Root/0/Config 0/Action 603/Fields1 12`
 */
key: string, a: string | null, b: string | null, };

/**
 * Which value of an action: its index, and how many wrappers of the older games to look into.
 */
export type FxValuePath = { index: number, inner: number, };

/**
 * A change of what varies a curve. `index` is the modifier's place in the curve's list.
 */
export type ModifierEdit = { "kind": "add", modifierType: number, } | { "kind": "remove", index: number, } | { "kind": "range", index: number, range: number, values: Array<number>, } | { "kind": "seed", index: number, component: number, seed: number, } | { "kind": "externalValue", index: number, id: number, } | { "kind": "factor", index: number, curve: CurveData, };

/**
 * A new value for one of an action's, in the units that it is shown in.
 */
export type NewFxValue = { "kind": "Numbers", "value": Array<number> } | { "kind": "Curve", "value": CurveData } | { "kind": "Constant", "value": Array<number> } | { "kind": "List", "value": Array<number> };

export type OfFx = { id: number, };

export type OfFxDoc = { doc: DocId, };

export type OfFxItem = { doc: DocId, item: number, };

export type OfFxState = { doc: DocId, 
/**
 * The index of the state whose configs are shown.
 */
state: number, };

export type OfFxTemplate = { name: string, };

export type OfFxText = { text: string, };

export type SaveFxTemplate = { doc: DocId, node: number, name: string, };

export type SetFxExit = { view: number, doc: DocId, exit: number, edit: ExitEdit, isLive: boolean, };

export type SetFxFavorites = { ids: Array<number>, isFavorite: boolean, };

export type SetFxModifier = { view: number, doc: DocId, action: number, path: FxValuePath, edit: ModifierEdit, isLive: boolean, };

export type SetFxNote = { doc: DocId, node: number, text: string, };

export type SetFxValue = { view: number, doc: DocId, action: number, path: FxValuePath, value: NewFxValue, 
/**
 * While it is dragged or typed. The value goes back with the next edit, so the last one has to come without this.
 */
isLive: boolean, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'fx/value/set': 'edit',
  'fx/value/modifier': 'edit',
  'fx/exit/set': 'edit',
  'fx/tree/edit': 'edit',
  'fx/tree/copy': 'edit',
  'fx/tree/clipboard': 'query',
  'fx/tree/nodes': 'query',
  'fx/tree/proxy': 'query',
  'fx/tree/slots': 'query',
  'fx/tree/exits-into': 'query',
  'fx/tree/action-choices': 'query',
  'fx/lookups/scan': 'task',
  'fx/lookups/used-by': 'query',
  'fx/lookups/using-resource': 'query',
  'fx/references/scan': 'task',
  'fx/references/info': 'edit',
  'fx/references/uses': 'edit',
  'fx/check/run': 'task',
  'fx/check/result': 'query',
  'fx/compare': 'query',
  'fx/notes/list': 'edit',
  'fx/notes/set': 'edit',
  'fx/templates/list': 'query',
  'fx/templates/exists': 'query',
  'fx/templates/save': 'edit',
  'fx/templates/remove': 'edit',
  'fx/templates/build-starters': 'task',
  'fx/favorites/list': 'edit',
  'fx/favorites/set': 'edit',
  'fx/favorites/visit': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'fx/value/set': { args: SetFxValue; result: Changes | null }
    'fx/value/modifier': { args: SetFxModifier; result: Changes | null }
    'fx/exit/set': { args: SetFxExit; result: Changes | null }
    'fx/tree/edit': { args: EditFxTree; result: FxTreeEdited }
    'fx/tree/copy': { args: OfFxItem; result: null }
    'fx/tree/clipboard': { args: null; result: FxClipboard }
    'fx/tree/nodes': { args: OfFxState; result: Array<FxNodeInfo> }
    'fx/tree/proxy': { args: OfFxItem; result: FxProxyInfo }
    'fx/tree/slots': { args: OfFxItem; result: Array<FxSlot> | null }
    'fx/tree/exits-into': { args: OfFxItem; result: number }
    'fx/tree/action-choices': { args: null; result: Array<FxActionChoice> | null }
    'fx/lookups/used-by': { args: OfFxDoc; result: FxUsedBy }
    'fx/lookups/using-resource': { args: OfFxText; result: Array<DocId> | null }
    'fx/references/info': { args: null; result: FxReferenceScan | null }
    'fx/references/uses': { args: OfFx; result: Array<FxExternalUse> }
    'fx/check/result': { args: null; result: FxProjectCheck | null }
    'fx/compare': { args: CompareFx; result: Array<FxValueDifference> | null }
    'fx/notes/list': { args: OfFxDoc; result: Array<FxNote> }
    'fx/notes/set': { args: SetFxNote; result: null }
    'fx/templates/list': { args: null; result: Array<string> }
    'fx/templates/exists': { args: OfFxTemplate; result: boolean }
    'fx/templates/save': { args: SaveFxTemplate; result: string }
    'fx/templates/remove': { args: OfFxTemplate; result: null }
    'fx/favorites/list': { args: null; result: FxFavorites }
    'fx/favorites/set': { args: SetFxFavorites; result: null }
    'fx/favorites/visit': { args: OfFx; result: null }
  }
  interface ProjectTasks {
    'fx/lookups/scan': { args: null; result: null }
    'fx/references/scan': { args: null; result: FxReferenceScan }
    'fx/check/run': { args: null; result: FxProjectCheck }
    'fx/templates/build-starters': { args: null; result: number }
  }
}
