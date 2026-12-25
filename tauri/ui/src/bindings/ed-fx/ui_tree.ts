// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { ChangedIds, Changes, DocId, Reveal } from '../contract'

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

export type EditFxCurve = { view: number, doc: DocId, action: number, 
/**
 * The index of the value.
 */
value: number, edit: FxCurveEdit, 
/**
 * While a key is dragged. The curve goes back with the next edit, so the last one has to come without this.
 */
isLive: boolean, };

export type FoldFx = { view: number, row: number, open: boolean, };

export type FxChoice = { name: string, value: number, description: string | null, };

/**
 * A part of a condition.
 */
export type FxConditionPart = { kind: FxPartKind, text: string, operator: string | null, 
/**
 * What the operator can be changed to.
 */
operators: Array<string>, value: number | null, index: number, parts: Array<FxConditionPart>, isEditable: boolean, 
/**
 * Of the newer games: the type of a side as the file has it. -4 is a number, -3 a value of the game, -2 unknown,
 * -1 the time in the state.
 */
sideType: number | null, };

/**
 * Which of the bands around a curve.
 */
export type FxCurveBand = { name: string, component: number, low: Array<number>, high: Array<number>, };

/**
 * A change of a curve as the curve editor shows it. `component` matters only for ComponentHermite, whose components have
 * keys of their own.
 */
export type FxCurveEdit = { "kind": "function", function: CurveFunction, } | { "kind": "loop", repeats: boolean, } | { "kind": "duration", duration: number, } | { "kind": "constant", values: Array<number>, } | { "kind": "addKey", component: number, position: number | null, } | { "kind": "removeKey", component: number, key: number, } | { "kind": "drag", component: number, key: number, position: number, value: number, } | { "kind": "position", component: number, key: number, position: number, } | { "kind": "values", component: number, key: number, part: FxKeyPart, values: Array<number>, };

export type FxCurveGraph = { 
/**
 * The time that it shows, from 0.
 */
span: number, 
/**
 * The values of each component, at even distances over the span.
 */
lines: Array<Array<number>>, 
/**
 * Where random modifiers can take the values.
 */
bands: Array<FxCurveBand>, };

export type FxExit = { item: number, name: string, 
/**
 * The index of a state, or -1 for the end.
 */
target: number, condition: FxConditionPart, isEditable: boolean, };

export type FxFileState = "Found" | "Missing" | "Pending";

/**
 * Which numbers of a key.
 */
export type FxKeyPart = "Value" | "Before" | "After";

export type FxModifier = { type: number, name: string, 
/**
 * The keys of the texts of its ranges, with a number for each component.
 */
ranges: Array<FxModifierRange>, seeds: Array<number>, 
/**
 * Which of the game's values gives the factor. None for a random one.
 */
external: number | null, 
/**
 * The factor by that value.
 */
factor: CurveData | null, };

export type FxModifierRange = { name: string, values: Array<number>, };

export type FxModifierType = { type: number, name: string, };

export type FxPartKind = "Compare" | "Logic" | "Not" | "Number" | "External" | "Argument" | "Named";

export type FxProxy = { id: number, name: string, 
/**
 * Whether it is another effect of the project.
 */
canOpen: boolean, 
/**
 * Why its nodes can't be put in the place of the node: a part of a key.
 */
refusal: string | null, };

/**
 * What a value can be the number of.
 */
export type FxResourceKind = "Texture" | "Model" | "Animation";

export type FxResourceNumbers = { kind: string, ids: Array<number>, };

/**
 * What an import would do.
 */
export type FxResourcePlan = { file: string, 
/**
 * How many binders have a file with this name. Every effect that uses it there gets the new one.
 */
replaces: number, 
/**
 * The names of the binders that it goes into.
 */
binders: Array<string>, };

/**
 * The number of a resource, and the file that the game loads for it.
 */
export type FxResourceValue = { kind: FxResourceKind, textureType: string | null, 
/**
 * None for the number of no file.
 */
file: string | null, state: FxFileState, 
/**
 * Whether the binders have been looked at, so that there are files to choose from.
 */
canBrowse: boolean, canImport: boolean, 
/**
 * Whether an animation can be imported for this model.
 */
hasAnimation: boolean, 
/**
 * The extensions of the files that can be imported, without the dot.
 */
extensions: Array<string>, };

export type FxShowing = "Show" | "Hide" | "Solo";

/**
 * What the tree shows, beside its rows.
 */
export type FxTreeInfo = { doc: DocId, 
/**
 * Whether it is one of the games up to Bloodborne, whose effects have no nodes to edit.
 */
isOlder: boolean, states: number, 
/**
 * How many whole effects it is made of, and which is shown. 0 for an effect that is just one.
 */
variants: number, variant: number, 
/**
 * Whether a new effect can be made of a node: that goes into the binders of this one.
 */
canExtract: boolean, 
/**
 * The row of the selected part, and the part itself.
 */
row: number | null, selected: FxTreeItem | null, };

/**
 * A row of the tree, for its menu.
 */
export type FxTreeItem = { 
/**
 * None for the heading of states, whose `near` is one of them.
 */
item: number | null, near: number | null, kind: FxTreeKind, 
/**
 * The name without what the label adds.
 */
name: string, index: number, 
/**
 * Of its siblings, itself among them.
 */
count: number, 
/**
 * Of a node: whether it can be moved, copied and deleted. The root can't.
 */
isEditable: boolean, 
/**
 * Of a node: whether it is hidden itself.
 */
isHidden: boolean, note: string, 
/**
 * The effect that a Proxy node starts.
 */
proxy: FxProxy | null, 
/**
 * Under Levels of Detail the order says how near the camera is.
 */
isLevel: boolean, 
/**
 * Of a call: whether it is one of a fixed number of values.
 */
isFixed: boolean, 
/**
 * Of a state: whether its configs are previewed.
 */
isPreviewed: boolean, 
/**
 * Of a config: the states that use it. None if the node doesn't say.
 */
states: Array<number> | null, 
/**
 * Of an action of the newer games: its type, and the slot that others of its kind go into.
 */
actionType: number | null, slot: string | null, };

export type FxTreeKind = "States" | "State" | "Exit" | "Node" | "Config" | "Action" | "Call";

export type FxTypeChoice = { fileType: number, name: string, isCurrent: boolean, };

export type FxValue = { index: number, name: string, label: string, tip: string, isUnknown: boolean, isStored: boolean, content: FxValueContent, 
/**
 * Of Demon's Souls and Dark Souls II: how the game can store the value. Empty if it is no choice.
 */
types: Array<FxTypeChoice>, 
/**
 * The names of what varies a curve.
 */
modifiers: Array<string>, };

export type FxValueContent = { "kind": "Flag", value: boolean, } | { "kind": "Choice", value: number, choices: Array<FxChoice>, } | { "kind": "Resource", value: number, resource: FxResourceValue, 
/**
 * Whether it is stored as a curve.
 */
isCurve: boolean, } | { "kind": "Integer", value: number, } | { "kind": "Numbers", values: Array<number>, isColor: boolean, 
/**
 * Whether it is a curve that never changes.
 */
isCurve: boolean, } | { "kind": "Curve", summary: string, keys: Array<string>, } | { "kind": "Call", item: number, name: string, } | { "kind": "Text", text: string, 
/**
 * Whether it is another value times a factor.
 */
isWrapped: boolean, };

export type ImportFxResource = { resource: OfFxResource, path: string, };

export type InspectFx = { view: number, };

/**
 * The selected part.
 */
export type InspectedFx = { doc: DocId, item: number, content: InspectedFxPart, };

export type InspectedFxAction = { title: string, slot: string | null, description: string | null, 
/**
 * Why only the raw data is shown, if the values can't be.
 */
rawReason: string | null, values: Array<FxValue>, 
/**
 * Which value the curve editor shows.
 */
property: string | null, raw: RawFxAction | null, };

export type InspectedFxPart = { "kind": "Node", text: string, 
/**
 * Of an effect of Demon's Souls or Dark Souls II: the numbers of what it uses, by their kinds.
 */
lists: Array<FxResourceNumbers> | null, } | { "kind": "Config", text: string, } | { "kind": "State" } & InspectedFxState | { "kind": "Action" } & InspectedFxAction;

export type InspectedFxState = { item: number, index: number, 
/**
 * Whether the conditions are those of the newer games: two sides, which can be of any type.
 */
isNewer: boolean, 
/**
 * Of the newer games: how many nodes use another config than in the first state.
 */
changed: number, 
/**
 * How many states the exits can lead to.
 */
states: number, exits: Array<FxExit>, 
/**
 * Which of them is selected.
 */
exit: number | null, actions: Array<NamedFxItem>, };

export type NamedFxItem = { item: number, name: string, };

export type OfFxResource = { 
/**
 * The effect that uses it.
 */
doc: DocId, kind: FxResourceKind, id: number, textureType: string | null, };

export type OfFxTree = { view: number, };

export type PreviewFxState = { view: number, state: number, };

/**
 * The data as the file has it.
 */
export type RawFxAction = { lines: Array<string>, 
/**
 * Of the newer games.
 */
words: Array<RawFxWords>, };

export type RawFxWords = { title: string, 
/**
 * In hexadecimal, as an integer, and as a float.
 */
rows: Array<[string, string, string]>, };

export type ReadFxCurve = { view: number, 
/**
 * Shows the curve as it would be then, for a drag while the live preview is off.
 */
edit: FxCurveEdit | null, };

export type ReadFxResource = { text: string, };

export type SelectFxProperty = { view: number, name: string | null, };

export type SelectFxVariant = { view: number, variant: number, };

/**
 * Which nodes playback shows. It isn't in the file.
 */
export type ShowFxNodes = { view: number, 
/**
 * Null for all, which then are the branches of the root.
 */
node: number | null, how: FxShowing, };

/**
 * The curve that a view edits.
 */
export type ShownFxCurve = { doc: DocId, action: number, value: number, title: string, description: string | null, 
/**
 * The key of the text for what its position is, or its name if there is none.
 */
argument: string | null, isConverted: boolean, isColor: boolean, 
/**
 * Whether only its keys can be changed.
 */
isFixed: boolean, 
/**
 * The tangents of Hermite are the angles as stored.
 */
curve: CurveData, 
/**
 * Of ComponentHermite.
 */
duration: number, functions: Array<CurveFunction>, graph: FxCurveGraph, 
/**
 * None if the game has none.
 */
modifiers: Array<FxModifier> | null, modifierTypes: Array<FxModifierType>, };

export type SuggestFxResource = { 
/**
 * The file to import.
 */
path: string, };

export type SuggestedFxResource = { 
/**
 * The number in the name of the file, else the free one.
 */
id: number, free: number, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'fx/tree/fold': 'edit',
  'fx/tree/show': 'edit',
  'fx/view/preview-state': 'edit',
  'fx/view/select-variant': 'edit',
  'fx/view/select-property': 'edit',
  'fx/tree/info': 'query',
  'fx/inspector': 'query',
  'fx/curve': 'query',
  'fx/curve/edit': 'edit',
  'fx/resource/id': 'query',
  'fx/resource/suggest': 'query',
  'fx/resource/plan': 'query',
  'fx/resource/import': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'fx/tree/fold': { args: FoldFx; result: null }
    'fx/tree/show': { args: ShowFxNodes; result: null }
    'fx/view/preview-state': { args: PreviewFxState; result: null }
    'fx/view/select-variant': { args: SelectFxVariant; result: null }
    'fx/view/select-property': { args: SelectFxProperty; result: null }
    'fx/tree/info': { args: OfFxTree; result: FxTreeInfo | null }
    'fx/inspector': { args: InspectFx; result: InspectedFx | null }
    'fx/curve': { args: ReadFxCurve; result: ShownFxCurve | null }
    'fx/curve/edit': { args: EditFxCurve; result: Changes | null }
    'fx/resource/id': { args: ReadFxResource; result: number | null }
    'fx/resource/suggest': { args: SuggestFxResource; result: SuggestedFxResource }
    'fx/resource/plan': { args: OfFxResource; result: FxResourcePlan | null }
  }
  interface ProjectTasks {
    'fx/resource/import': { args: ImportFxResource; result: string }
  }
}
