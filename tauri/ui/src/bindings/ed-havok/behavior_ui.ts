// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { Choice, DocId } from '../contract'

export type BehaviorAction = { "kind": "RemoveBinding", object: number, binding: number, } | { "kind": "Unlink", row: number, } | { "kind": "EnableModifier", object: number, enabled: boolean, } | { "kind": "DuplicateModifier", object: number, } | { "kind": "DeleteModifier", object: number, } | { "kind": "AddModifier", list: number, template: number, };

export type BehaviorActionOn = { object: number, label: string, };

/**
 * What the menu of an object has besides what all of its kind have.
 */
export type BehaviorActions = { 
/**
 * Whether a variable can drive a field of it.
 */
isBindable: boolean, 
/**
 * Those that can be removed.
 */
bindings: Array<BehaviorActionOn>, 
/**
 * For a list of modifiers: one of each class, which can be copied into it.
 */
modifiers: Array<BehaviorTemplateModifier>, };

/**
 * The animations of the character that the behavior is of.
 */
export type BehaviorAnimationsInfo = { character: string, 
/**
 * The file for which `havok/properties/load` has to read them.
 */
unread: number | null, timeActs: number, files: number, error: string | null, };

export type BehaviorClassCount = { name: string, count: number, };

/**
 * What the Contents window lists.
 */
export type BehaviorContents = "Outline" | "Animations" | "StateMachines" | "Selectors" | "Clips" | "Variables" | "Events" | "Modifiers" | "Objects";

/**
 * A node that leads to an object.
 */
export type BehaviorCrumb = { object: number, name: string, label: string, };

/**
 * A dialog, with what it is about: ids of objects, or of the names of events and variables.
 */
export type BehaviorForm = { "kind": "AddAnimation", selector: number, } | { "kind": "CloneState", state: number, } | { "kind": "AddTransition", machine: number | null, from: number | null, to: number | null, } | { "kind": "NewAction", object: number, } | { "kind": "Duplicate", object: number, } | { "kind": "Delete", objects: Array<number>, } | { "kind": "BindVariable", object: number, } | { "kind": "AddVariable" } | { "kind": "DuplicateVariable", variable: number, } | { "kind": "DeleteVariable", variable: number, } | { "kind": "AddEvent" } | { "kind": "DeleteEvents", events: Array<number>, } | { "kind": "Paste", target: number | null, };

export type BehaviorFormArgs = { view: number, form: BehaviorForm, 
/**
 * What the user changed, by the keys of the fields.
 */
values: BehaviorFormValues, };

export type BehaviorFormInput = { "kind": "Text" } | { "kind": "Number" } | { "kind": "Choice", options: Array<Choice>, } | { "kind": "Name", of: BehaviorContents, text: string, };

export type BehaviorFormItem = { "kind": "Heading", text: string, tip: string, } | { "kind": "Text", text: string, tone: BehaviorFormTone, tip: string | null, 
/**
 * 1 for a point of a list, 2 for one below that.
 */
depth: number, 
/**
 * A button that fills in a field.
 */
offer: BehaviorFormOffer | null, } | { "kind": "Field", key: string, label: string, value: string, input: BehaviorFormInput, tip: string | null, error: string | null, } | { "kind": "Check", key: string, label: string, value: boolean, tip: string | null, } | { "kind": "Ticks", key: string, label: string, names: Array<string>, ticked: Array<string>, };

export type BehaviorFormOffer = { key: string, value: string, label: string, tip: string, };

export type BehaviorFormTone = "Plain" | "Muted" | "Good" | "Warning" | "Error";

/**
 * What the user changed. Each field has one text, but for those with any number of ticks.
 */
export type BehaviorFormValues = { [key in string]: Array<string> };

/**
 * What a dialog shows.
 */
export type BehaviorFormView = { title: string, items: Array<BehaviorFormItem>, 
/**
 * Whether it can be done at all.
 */
canApply: boolean, 
/**
 * It takes something out of the file.
 */
isDeletion: boolean, };

/**
 * The states of a state machine. It changes with the document.
 */
export type BehaviorGraph = { states: Array<BehaviorGraphState>, links: Array<BehaviorGraphLink>, };

/**
 * The transitions from one state to another, by their positions in the list.
 */
export type BehaviorGraphLink = { from: number, to: number, transitions: Array<BehaviorGraphTransition>, };

export type BehaviorGraphState = { object: number, name: string, label: string, 
/**
 * What it plays, with what that is.
 */
generator: string | null, 
/**
 * The state machine that it plays.
 */
machine: number | null, isStart: boolean, 
/**
 * The transitions to it from every other state.
 */
wildcards: Array<BehaviorGraphTransition>, 
/**
 * Where it is, in columns and rows as large as the largest state.
 */
x: number, y: number, };

export type BehaviorGraphTransition = { object: number, 
/**
 * The name of its event, or `#` and the number of one that has none.
 */
event: string, };

/**
 * Which state machine the graph shows, and what is selected in it.
 */
export type BehaviorGraphView = { doc: DocId, 
/**
 * Null in a file without any.
 */
machine: BehaviorCrumb | null, 
/**
 * The state machines above it, the outermost first.
 */
path: Array<BehaviorCrumb>, canGoBack: boolean, follows: boolean, state: number | null, transitions: Array<number>, };

/**
 * Goes back to the node of the outline that was selected before, or forward again.
 */
export type BehaviorHistory = { view: number, isForward: boolean, };

/**
 * All events or all variables, to choose one.
 */
export type BehaviorNamesOf = { view: number, names: BehaviorContents, };

export type BehaviorPaste = "Done" | "Asks";

/**
 * What the dialog says around its list.
 */
export type BehaviorRegistration = { character: string, 
/**
 * The behavior files of the character, by their ids.
 */
files: Array<Choice>, file: number, animations: number, toAdd: number, registered: number, notAdmitted: number, noSelector: number, 
/**
 * How many clips would be added.
 */
clips: number, };

/**
 * What is selected in a behavior: an object, an event or a variable.
 */
export type BehaviorSelected = { contents: BehaviorContents, 
/**
 * The id of the object. Null for an event or a variable.
 */
object: number | null, label: string, 
/**
 * The last of the nodes that lead to the object, and how many are before these.
 */
path: Array<BehaviorCrumb>, before: number, 
/**
 * Where a modifier runs.
 */
heldBy: string | null, 
/**
 * All that is selected, by the ids that dialogs and actions take.
 */
picked: Array<number>, 
/**
 * How many rows `behavior/uses` has.
 */
uses: number, 
/**
 * The names of all selected events or variables, in the order of the file.
 */
names: Array<string>, };

export type BehaviorSharedFile = { name: string, link: string, };

export type BehaviorTemplateModifier = { object: number, class: string, name: string, };

/**
 * What a view shows of its behavior. It changes with every `view-changed` of the view, with the document, and when files are saved.
 */
export type BehaviorViewInfo = { doc: DocId, contents: BehaviorContents, 
/**
 * The table of animations is only there for files with selectors.
 */
hasSelectors: boolean, 
/**
 * The row of the list that is active, also when a search hides it.
 */
active: number | null, 
/**
 * Goes up when something else than a click selected.
 */
jumps: number, canGoBack: boolean, canGoForward: boolean, events: number, hasDuplicateEvents: boolean, 
/**
 * For a file without events: the name of the file in the same binder that has them, and the link to it.
 */
shared: BehaviorSharedFile | null, 
/**
 * The classes of the modifiers, by name.
 */
modifiers: Array<BehaviorClassCount>, animations: BehaviorAnimationsInfo, 
/**
 * Whether selectors say if they are for a base pose.
 */
hasBasePoses: boolean, 
/**
 * Whether the dialog of `behavior/registration` is open.
 */
isRegistering: boolean, 
/**
 * Set as long as `behavior/changes/load` has something to do for the colours: another number after each edit.
 */
uncompared: number | null, };

/**
 * Copies clips, selectors and state machines, or a variable. Gives how many.
 */
export type CopyBehavior = { view: number, objects: Array<number>, };

export type DoBehavior = { view: number, action: BehaviorAction, };

/**
 * Another behavior file of the character.
 */
export type FileOfRegistration = { view: number, file: number, };

/**
 * Whether the graph shows the state machine of what is selected in the Contents window.
 */
export type FollowBehaviorSelection = { view: number, follows: boolean, };

/**
 * Whether the clips of an animation are added, by its row in `behavior/registration`.
 */
export type IncludeRegistration = { view: number, row: number, included: boolean, };

export type OfBehaviorAction = { view: number, object: number, };

/**
 * Something in the behavior that a view shows.
 */
export type OfBehaviorObject = { view: number, object: number, };

export type OfBehaviorView = { view: number, };

export type OfRegistration = { view: number, 
/**
 * Also for the selectors whose offset type doesn't have the category.
 */
all: boolean, };

export type OfStateMachine = { view: number, machine: number, };

/**
 * Opens or closes a row of the outline.
 */
export type OpenBehaviorNode = { view: number, row: number, open: boolean, };

export type PasteBehavior = { view: number, 
/**
 * What is selected, for all but variables.
 */
target: number | null, };

/**
 * A state, the transitions of a link, both for a link that is only drawn as long as the state is selected, or nothing.
 */
export type SelectInBehaviorGraph = { view: number, state: number | null, transitions: Array<number>, };

export type ShowBehaviorContents = { view: number, contents: BehaviorContents, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'behavior/contents': 'edit',
  'behavior/navigate': 'edit',
  'behavior/history': 'edit',
  'behavior/show-modifier': 'edit',
  'behavior/outline/open': 'edit',
  'behavior/view/info': 'query',
  'behavior/view/selected': 'query',
  'behavior/view/edited': 'query',
  'behavior/changes/load': 'task',
  'behavior/animations/reload': 'task',
  'behavior/graph/view': 'query',
  'behavior/graph': 'query',
  'behavior/graph/open': 'edit',
  'behavior/graph/back': 'edit',
  'behavior/graph/follow': 'edit',
  'behavior/graph/select': 'edit',
  'behavior/copy': 'query',
  'behavior/paste': 'task',
  'behavior/actions': 'query',
  'behavior/do': 'task',
  'behavior/form': 'query',
  'behavior/form/names': 'query',
  'behavior/form/apply': 'task',
  'behavior/registration/info': 'query',
  'behavior/registration/include': 'edit',
  'behavior/registration/file': 'edit',
  'behavior/registration/close': 'edit',
  'behavior/registration/apply': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'behavior/contents': { args: ShowBehaviorContents; result: null }
    'behavior/navigate': { args: OfBehaviorObject; result: null }
    'behavior/history': { args: BehaviorHistory; result: null }
    'behavior/show-modifier': { args: OfBehaviorObject; result: null }
    'behavior/outline/open': { args: OpenBehaviorNode; result: null }
    'behavior/view/info': { args: OfBehaviorView; result: BehaviorViewInfo | null }
    'behavior/view/selected': { args: OfBehaviorView; result: BehaviorSelected | null }
    'behavior/view/edited': { args: OfBehaviorView; result: BehaviorSelected | null }
    'behavior/graph/view': { args: OfBehaviorView; result: BehaviorGraphView | null }
    'behavior/graph': { args: OfStateMachine; result: BehaviorGraph }
    'behavior/graph/open': { args: OfStateMachine; result: null }
    'behavior/graph/back': { args: OfBehaviorView; result: null }
    'behavior/graph/follow': { args: FollowBehaviorSelection; result: null }
    'behavior/graph/select': { args: SelectInBehaviorGraph; result: null }
    'behavior/copy': { args: CopyBehavior; result: number }
    'behavior/actions': { args: OfBehaviorAction; result: BehaviorActions }
    'behavior/form': { args: BehaviorFormArgs; result: BehaviorFormView }
    'behavior/form/names': { args: BehaviorNamesOf; result: Array<Choice> }
    'behavior/registration/info': { args: OfRegistration; result: BehaviorRegistration | null }
    'behavior/registration/include': { args: IncludeRegistration; result: null }
    'behavior/registration/file': { args: FileOfRegistration; result: null }
    'behavior/registration/close': { args: OfBehaviorView; result: null }
  }
  interface ProjectTasks {
    'behavior/changes/load': { args: OfBehaviorView; result: null }
    'behavior/animations/reload': { args: OfBehaviorView; result: null }
    'behavior/paste': { args: PasteBehavior; result: BehaviorPaste }
    'behavior/do': { args: DoBehavior; result: null }
    'behavior/form/apply': { args: BehaviorFormArgs; result: null }
    'behavior/registration/apply': { args: OfRegistration; result: null }
  }
}
