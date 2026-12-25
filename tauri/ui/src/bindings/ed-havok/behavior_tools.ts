// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { DocId } from '../contract'

export type ApplyBehaviorPlan = { view: number, plan: number, };

/**
 * What there is to choose from.
 */
export type BehaviorAssignChoices = { 
/**
 * The fields that at least one of the objects has, in the order that they are found.
 */
members: Array<BehaviorAssignMember>, 
/**
 * Those of the file that is shown.
 */
variables: Array<BehaviorAssignVariable>, 
/**
 * The types that a new variable can have.
 */
types: Array<string>, };

export type BehaviorAssignFile = { 
/**
 * `c0000/c0000.hkx`
 */
label: string, 
/**
 * What becomes of the variable there.
 */
variable: string, 
/**
 * How many objects there are of each status.
 */
counts: string, };

export type BehaviorAssignMember = { 
/**
 * Without `m_`.
 */
name: string, 
/**
 * `Single`
 */
ty: string, 
/**
 * How many objects have it.
 */
count: number, 
/**
 * The type of variable that suits it.
 */
suggested: string, };

/**
 * What an assignment does.
 */
export type BehaviorAssignPlan = { id: number, files: Array<BehaviorAssignFile>, 
/**
 * How many bindings are made or changed.
 */
changes: number, };

export type BehaviorAssignSettings = { variable: string, 
/**
 * Of a new variable.
 */
ty: string, initial: number, 
/**
 * Whether files that don't have the variable get it.
 */
create: boolean, member: string, 
/**
 * What is bound to something else gets the variable instead.
 */
replace: boolean, };

export type BehaviorAssignVariable = { name: string, 
/**
 * `VARIABLE_TYPE_REAL`
 */
ty: string, };

/**
 * What came of an assignment.
 */
export type BehaviorAssigned = { text: string, 
/**
 * The bindings that couldn't be made, and why.
 */
errors: Array<string>, };

/**
 * To open its file, find the binder with [`find_behavior_binder`](super::find_behavior_binder).
 */
export type BehaviorBookmark = { 
/**
 * `c0000`.
 */
binder: string, 
/**
 * The name of the file as it is in the binder.
 */
file: string, object: ObjectLocator, 
/**
 * What the outline called the object.
 */
label: string, };

export type BehaviorChangesInfo = { state: BehaviorChangesState, 
/**
 * Of the comparison.
 */
added: number, removed: number, modified: number, 
/**
 * How often the file was edited. The list needs it to know that its rows are others.
 */
version: number, };

/**
 * What is known of the changes of a file. `behavior/changes/load` finds out more.
 */
export type BehaviorChangesState = "Unknown" | "New" | "Unchanged" | "Unavailable" | "Compared" | "Outdated";

export type BehaviorComparison = "Equals" | "NotEquals" | "Less" | "Greater" | "Contains";

/**
 * A value that a field must have.
 */
export type BehaviorCondition = { 
/**
 * Its name, with or without `m_`.
 */
field: string, comparison: BehaviorComparison, value: string, };

/**
 * A field that at least one of the objects has.
 */
export type BehaviorEditField = { 
/**
 * Without `m_`.
 */
name: string, 
/**
 * `Single`
 */
ty: string, 
/**
 * How many objects have it.
 */
count: number, kind: BehaviorFieldKind, 
/**
 * What a step can do with it. None when none can change it.
 */
operators: Array<BehaviorStepOperator>, 
/**
 * The names of an enum's values.
 */
options: Array<string>, };

export type BehaviorEditStep = { 
/**
 * Without `m_`.
 */
field: string, operator: BehaviorStepOperator, value: string, 
/**
 * The end of a range, or what a text is replaced with.
 */
value2: string, };

export type BehaviorEditTool = "Assign" | "MassEdit";

export type BehaviorFieldKind = "Unsupported" | "Number" | "Vector" | "Bool" | "Enum" | "Text";

/**
 * What the steps do.
 */
export type BehaviorMassEditPlan = { id: number, changes: number, objects: number, files: number, 
/**
 * How many objects stay as they are.
 */
unchanged: number, 
/**
 * How many changes are to fields that a variable drives, so that the game doesn't use their value.
 */
bound: number, 
/**
 * How many objects a step can't be done to, which are left out.
 */
skipped: number, };

export type BehaviorMassEdited = { objects: number, files: number, };

export type BehaviorObjectKind = "Clips" | "Selectors" | "AnyBindable" | "All" | "StateMachines" | "States" | "Generators" | "Modifiers";

export type BehaviorObjectQuery = { 
/**
 * All behavior files of the binder, and not only the one that is shown.
 */
inBinder: boolean, kind: BehaviorObjectKind, 
/**
 * Texts to find. Empty ones don't count.
 */
class: string, name: string, 
/**
 * Names of animations with commas or spaces between, where `*` and `?` stand for anything.
 */
animation: string, 
/**
 * The state machine that the object is in.
 */
machine: string, conditions: Array<BehaviorCondition>, 
/**
 * Whether the class, the name and the state machine must be the whole text.
 */
exact: boolean, };

/**
 * What was found, and whether it is still so.
 */
export type BehaviorObjectsFound = { 
/**
 * For the lists and plans.
 */
id: number, query: BehaviorObjectQuery, count: number, 
/**
 * In how many files, and in how many was looked.
 */
files: number, searched: number, 
/**
 * Those that couldn't be read, with the reasons.
 */
failed: Array<string>, 
/**
 * Whether something was edited since, or the view shows another file.
 */
isStale: boolean, };

/**
 * What a tool has to say about its last run, also while that isn't over.
 */
export type BehaviorScanInfo = { 
/**
 * Another number for each run. The list needs it, and `count`, to know that there are other rows.
 */
run: number, state: ScanState, 
/**
 * Null before the first run.
 */
scope: ScanScope | null, 
/**
 * The file, when the scope was one.
 */
doc: DocId | null, count: number, files: number, 
/**
 * That it was stopped, or that there is more.
 */
notes: Array<string>, 
/**
 * The first files that couldn't be read, with the reasons.
 */
failed: Array<string>, };

export type BehaviorScanTool = "Search" | "Problems";

export type BehaviorStepOperator = "Set" | "Add" | "Subtract" | "MultiplyBy" | "DivideBy" | "AtLeast" | "AtMost" | "SetRandom" | "AddRandom" | "Toggle" | "Prefix" | "Suffix" | "Replace";

export type BehaviorTemplateClip = { animation: number, name: string, 
/**
 * The group that it is of.
 */
group: string, status: BehaviorTemplateStatus, targets: Array<BehaviorTemplateTarget>, isIncluded: boolean, 
/**
 * Whether the character has no file with the animation.
 */
isMissing: boolean, };

export type BehaviorTemplateFile = { wanted: string, shown: string, };

export type BehaviorTemplateGroup = { name: string, description: string, isDefault: boolean, 
/**
 * The first ones, for a tip.
 */
ids: string, count: number, };

/**
 * What the user can choose for a template.
 */
export type BehaviorTemplateInfo = { name: string, description: string, isFromProject: boolean, 
/**
 * Whether it adds states, and not clips.
 */
isState: boolean, category: BehaviorTemplateNumber, 
/**
 * -1 for none.
 */
reference: BehaviorTemplateNumber, 
/**
 * Whether it does nothing without a reference.
 */
needsReference: boolean, groups: Array<BehaviorTemplateGroup>, first: BehaviorTemplateNumber, count: BehaviorTemplateNumber, step: BehaviorTemplateNumber, };

export type BehaviorTemplateInputs = { category: number, reference: number, 
/**
 * Takes the animations of the reference, and not those of the groups.
 */
fromReference: boolean, groups: Array<number>, first: number, count: number, step: number, 
/**
 * The name of the state that is copied. Without one, or when it isn't there any more, that is the one that suits best.
 */
state: string | null, 
/**
 * The animations of the rows that the user left out.
 */
excluded: Array<number>, };

export type BehaviorTemplateNewState = { animation: number, name: string, animationName: string, 
/**
 * With `=` before those that the file has, and `+` before the others.
 */
events: string, exists: boolean, users: number, isIncluded: boolean, isMissing: boolean, };

export type BehaviorTemplateNumber = { value: number, min: number, max: number, };

export type BehaviorTemplatePlan = { 
/**
 * The file, when the template is for another one.
 */
otherFile: BehaviorTemplateFile | null, what: BehaviorTemplateRows, 
/**
 * How many clips or states are added.
 */
adds: number, 
/**
 * What to do afterwards.
 */
notes: Array<string>, 
/**
 * What the scripts need for the new states.
 */
snippet: string, };

export type BehaviorTemplateRows = { "kind": "Clips", 
/**
 * `a650`
 */
category: string, reference: string, 
/**
 * How many clips the selectors have of each.
 */
inUse: number, referenceInUse: number, rows: Array<BehaviorTemplateClip>, } | { "kind": "States", category: string, 
/**
 * Those that can be copied, and which one is.
 */
states: Array<BehaviorTemplateState>, state: number, rows: Array<BehaviorTemplateNewState>, } | { "kind": "NoMachine", machine: string, } | { "kind": "NoState", machine: string, pattern: string, };

export type BehaviorTemplateState = { name: string, 
/**
 * `a000, a001`
 */
categories: string, events: string, 
/**
 * Whether it has a clip of the category.
 */
hasCategory: boolean, };

export type BehaviorTemplateStatus = "Add" | "Registered" | "NoSelector";

export type BehaviorTemplateTarget = { selector: string, offsetType: string, hasClip: boolean, 
/**
 * The animation of the clip that the new one is a copy of.
 */
copyOf: string | null, };

export type BehaviorTemplates = { templates: Array<BehaviorTemplateInfo>, 
/**
 * Which files can't be used, and why.
 */
errors: Array<string>, 
/**
 * Where the app and the project have theirs.
 */
appFolder: string, projectFolder: string, };

/**
 * The bookmarks in a file.
 */
export type BookmarkedBehavior = { 
/**
 * `c0000/c0000.hkx`.
 */
label: string, bookmarks: Array<BehaviorBookmark>, };

export type CheckBehaviors = { view: number, scope: ScanScope, };

export type FindBehaviorObjects = { view: number, tool: BehaviorEditTool, query: BehaviorObjectQuery, };

/**
 * Finds an object again in a file that is read anew. Most have no name of their own, so its number is needed too. It is another
 * one after an edit that adds or removes such an object before it.
 */
export type ObjectLocator = { 
/**
 * `hkbStateMachine`, `StateInfo`.
 */
class: string, 
/**
 * Its `m_name`, or nothing.
 */
name: string, 
/**
 * Which one it is of those with this class and name, in the order of [`Symbols::objects`](super::super::Symbols::objects).
 */
ordinal: number, };

export type OfBehaviorBookmark = { view: number, bookmark: BehaviorBookmark, };

export type OfBehaviorEditTool = { view: number, tool: BehaviorEditTool, };

export type OfBehaviorScan = { view: number, tool: BehaviorScanTool, };

export type OfBehaviorToolObject = { view: number, object: number, };

export type OfBehaviorView = { view: number, };

export type PlanBehaviorAssignment = { view: number, 
/**
 * Of what was found.
 */
found: number, settings: BehaviorAssignSettings, };

export type PlanBehaviorMassEdit = { view: number, 
/**
 * Of what was found.
 */
found: number, 
/**
 * At least one.
 */
steps: Array<BehaviorEditStep>, };

/**
 * Puts a value back to the game's, or all of an object.
 */
export type RevertBehaviorChange = { view: number, 
/**
 * Of `behavior/changes/rows`.
 */
row: number, 
/**
 * Those of the list with the row.
 */
version: number, };

/**
 * Which behavior files are scanned.
 */
export type ScanScope = "File" | "Binder" | "Modified" | "All";

export type ScanState = "New" | "Running" | "Done" | "Cancelled";

/**
 * What the search of the Behavior Editor looks for (`HavokBehaviorSearchTool.cs`).
 */
export type Search = { mode: SearchMode, 
/**
 * Case and the spaces around it don't matter. Nothing is found without a text.
 */
text: string, 
/**
 * Whether it must be the whole name.
 */
exact: boolean, };

export type SearchBehaviors = { view: number, scope: ScanScope, search: Search, };

export type SearchMode = "Event" | "Variable" | "Animation" | "State" | "Name";

/**
 * Which template is used on the file that the view shows, and with what.
 */
export type UseBehaviorTemplate = { view: number, 
/**
 * Its place in the list that was loaded last.
 */
template: number, inputs: BehaviorTemplateInputs, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'behavior/search': 'task',
  'behavior/check': 'task',
  'behavior/scan': 'query',
  'behavior/bookmarks': 'query',
  'behavior/bookmark': 'query',
  'behavior/bookmark/show': 'edit',
  'behavior/bookmark/toggle': 'task',
  'behavior/bookmark/remove': 'task',
  'behavior/changes': 'query',
  'behavior/changes/revert': 'edit',
  'behavior/templates/load': 'task',
  'behavior/template/plan': 'query',
  'behavior/template/apply': 'task',
  'behavior/edit/find': 'task',
  'behavior/edit/found': 'query',
  'behavior/edit/forget': 'edit',
  'behavior/assign/choices': 'query',
  'behavior/assign/plan': 'edit',
  'behavior/assign/apply': 'edit',
  'behavior/mass-edit/fields': 'query',
  'behavior/mass-edit/plan': 'edit',
  'behavior/mass-edit/apply': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'behavior/scan': { args: OfBehaviorScan; result: BehaviorScanInfo }
    'behavior/bookmarks': { args: OfBehaviorView; result: Array<BookmarkedBehavior> }
    'behavior/bookmark': { args: OfBehaviorToolObject; result: boolean | null }
    'behavior/bookmark/show': { args: OfBehaviorBookmark; result: null }
    'behavior/changes': { args: OfBehaviorView; result: BehaviorChangesInfo | null }
    'behavior/changes/revert': { args: RevertBehaviorChange; result: null }
    'behavior/template/plan': { args: UseBehaviorTemplate; result: BehaviorTemplatePlan | null }
    'behavior/edit/found': { args: OfBehaviorEditTool; result: BehaviorObjectsFound | null }
    'behavior/edit/forget': { args: OfBehaviorEditTool; result: null }
    'behavior/assign/choices': { args: OfBehaviorView; result: BehaviorAssignChoices | null }
    'behavior/assign/plan': { args: PlanBehaviorAssignment; result: BehaviorAssignPlan }
    'behavior/assign/apply': { args: ApplyBehaviorPlan; result: BehaviorAssigned }
    'behavior/mass-edit/fields': { args: OfBehaviorView; result: Array<BehaviorEditField> | null }
    'behavior/mass-edit/plan': { args: PlanBehaviorMassEdit; result: BehaviorMassEditPlan }
    'behavior/mass-edit/apply': { args: ApplyBehaviorPlan; result: BehaviorMassEdited }
  }
  interface ProjectTasks {
    'behavior/search': { args: SearchBehaviors; result: null }
    'behavior/check': { args: CheckBehaviors; result: null }
    'behavior/bookmark/toggle': { args: OfBehaviorToolObject; result: null }
    'behavior/bookmark/remove': { args: OfBehaviorBookmark; result: null }
    'behavior/templates/load': { args: OfBehaviorView; result: BehaviorTemplates }
    'behavior/template/apply': { args: UseBehaviorTemplate; result: string }
    'behavior/edit/find': { args: FindBehaviorObjects; result: null }
  }
}
