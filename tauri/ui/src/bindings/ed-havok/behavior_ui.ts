// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { DocId } from '../contract'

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
 * Goes back to the node of the outline that was selected before, or forward again.
 */
export type BehaviorHistory = { view: number, isForward: boolean, };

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
 * How many rows `behavior/uses` has.
 */
uses: number, 
/**
 * The names of all selected events or variables, in the order of the file.
 */
names: Array<string>, };

export type BehaviorSharedFile = { name: string, link: string, };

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
 * Set as long as `behavior/changes/load` has something to do for the colours: another number after each edit.
 */
uncompared: number | null, };

/**
 * Something in the behavior that a view shows.
 */
export type OfBehaviorObject = { view: number, object: number, };

export type OfBehaviorView = { view: number, };

/**
 * Opens or closes a row of the outline.
 */
export type OpenBehaviorNode = { view: number, row: number, open: boolean, };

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
  'behavior/changes/load': 'task',
  'behavior/animations/reload': 'task',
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
  }
  interface ProjectTasks {
    'behavior/changes/load': { args: OfBehaviorView; result: null }
    'behavior/animations/reload': { args: OfBehaviorView; result: null }
  }
}
