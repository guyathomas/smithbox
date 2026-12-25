// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { DocId } from '../contract'

export type AppliedBehaviorScript = { 
/**
 * Not so when it is what the script has.
 */
isChanged: boolean, 
/**
 * Of the script, afterwards.
 */
revision: number, };

/**
 * Gives a script the text that was typed, as one step.
 */
export type ApplyBehaviorScript = { view: number, script: DocId, text: string, 
/**
 * Of the script, when the text was typed.
 */
revision: number, 
/**
 * It was typed over the text that was applied just before, too.
 */
follows: boolean, };

/**
 * What the scripts of a behavior say about its events. It changes with the list of the events, its selection and the scripts.
 */
export type BehaviorScriptEvents = { 
/**
 * The names of all scripts of the behavior.
 */
scripts: string, 
/**
 * Until then nothing else is known.
 */
isRead: boolean, 
/**
 * Names of events (`W_…`) in the scripts that the behavior doesn't have. The first of them, and the number of all.
 */
missing: Array<string>, missingCount: number, 
/**
 * The first lines that name the event that is selected. Null when none is.
 */
mentions: Array<BehaviorScriptMention> | null, hasMore: boolean, 
/**
 * The names of the scripts with these lines.
 */
naming: string, };

export type BehaviorScriptFunction = { name: string, line: number, };

export type BehaviorScriptItem = { path: string, name: string, 
/**
 * Null until it is read, and when it can't be.
 */
script: DocId | null, error: string | null, isUnsaved: boolean, };

export type BehaviorScriptMention = { path: string, name: string, 
/**
 * From 0.
 */
line: number, function: string | null, text: string, };

/**
 * The text of a script, with what the window says about it.
 */
export type BehaviorScriptText = { script: DocId, name: string, text: string, revision: number, fromProject: boolean, 
/**
 * The file has the source, and no bytecode.
 */
isText: boolean, isAnnotated: boolean, 
/**
 * Each with its line, from 0.
 */
functions: Array<BehaviorScriptFunction>, 
/**
 * How many Japanese names `behavior/script/name-official` would replace.
 */
officialNames: number, };

/**
 * The scripts that go with the behavior of a view. It changes with every `view-changed`, and with the scripts.
 */
export type BehaviorScripts = { scripts: Array<BehaviorScriptItem>, 
/**
 * The place in `scripts` of the one that is shown.
 */
shown: number, jump: ScriptJump | null, canGoBack: boolean, 
/**
 * Set while `behavior/scripts/load` has something to read: for which file.
 */
unread: number | null, };

/**
 * The result of a check, and the text that it is for.
 */
export type CheckedBehaviorScript = { script: DocId, revision: number, problems: Array<ScriptProblem>, 
/**
 * How many functions the script defines.
 */
functions: number, 
/**
 * How many names it gives to `env` and `act`.
 */
names: number, seconds: number, };

/**
 * A word of a line that the mouse rests on.
 */
export type HoverBehaviorScript = { view: number, 
/**
 * The line up to the word, as it is typed.
 */
before: string, 
/**
 * With its quotes when it is a string.
 */
word: string, isString: boolean, };

/**
 * Reads the scripts that go with the file of a view, unless that was done.
 */
export type LoadBehaviorScripts = { view: number, 
/**
 * All that have no unsaved change are read again. Their steps can't be undone any more.
 */
again: boolean, };

/**
 * A script that was read, in the window of a view.
 */
export type OfBehaviorScript = { view: number, script: DocId, };

export type OfBehaviorView = { view: number, };

/**
 * What is shown about a word of a script that the mouse rests on. An empty text is one that isn't there.
 */
export type ScriptHover = { signature: string, 
/**
 * An empty line starts a paragraph.
 */
description: string, params: Array<ScriptHoverParam>, returns: string, notes: Array<string>, 
/**
 * Nobody has confirmed it in the game.
 */
unverified: boolean, };

export type ScriptHoverParam = { name: string, format: string, description: string, optional: boolean, };

/**
 * A line to show.
 */
export type ScriptJump = { 
/**
 * From 0.
 */
line: number, 
/**
 * Another for each jump, so that a line can be shown twice.
 */
number: number, };

export type ScriptProblem = { severity: ScriptSeverity, 
/**
 * From 1. Null when it isn't known.
 */
line: number | null, message: string, };

export type ScriptSeverity = "Error" | "Warning";

export type ScriptSuggestion = { name: string, kind: ScriptSuggestionKind, detail: string, 
/**
 * What is typed for it. Null for the name.
 */
insert: string | null, };

export type ScriptSuggestionKind = "Env" | "Act" | "Function" | "Engine" | "Event" | "Variable";

/**
 * Shows a script, and a line of it.
 */
export type ShowBehaviorScript = { view: number, path: string, 
/**
 * From 0. Null leaves the caret where it was in that script.
 */
line: number | null, 
/**
 * The line of the caret now, to come back to.
 */
from: number | null, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'behavior/scripts/load': 'task',
  'behavior/scripts': 'query',
  'behavior/script': 'query',
  'behavior/script/show': 'edit',
  'behavior/script/back': 'edit',
  'behavior/script/check': 'task',
  'behavior/script/apply': 'edit',
  'behavior/script/revert': 'edit',
  'behavior/script/name-official': 'edit',
  'behavior/scripts/events': 'query',
  'behavior/script/suggest': 'query',
  'behavior/script/hover': 'query',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'behavior/scripts': { args: OfBehaviorView; result: BehaviorScripts }
    'behavior/script': { args: OfBehaviorScript; result: BehaviorScriptText | null }
    'behavior/script/show': { args: ShowBehaviorScript; result: null }
    'behavior/script/back': { args: OfBehaviorView; result: null }
    'behavior/script/apply': { args: ApplyBehaviorScript; result: AppliedBehaviorScript }
    'behavior/script/revert': { args: OfBehaviorScript; result: null }
    'behavior/script/name-official': { args: OfBehaviorScript; result: number }
    'behavior/scripts/events': { args: OfBehaviorView; result: BehaviorScriptEvents | null }
    'behavior/script/suggest': { args: OfBehaviorScript; result: Array<ScriptSuggestion> }
    'behavior/script/hover': { args: HoverBehaviorScript; result: ScriptHover | null }
  }
  interface ProjectTasks {
    'behavior/scripts/load': { args: LoadBehaviorScripts; result: null }
    'behavior/script/check': { args: OfBehaviorScript; result: CheckedBehaviorScript }
  }
}
