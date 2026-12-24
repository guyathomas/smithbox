// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

export type AppliedEsdCode = { state: EsdCodeState, 
/**
 * Of the document, afterwards.
 */
version: number, 
/**
 * Why nothing was changed.
 */
problem: EsdCodeProblem | null, 
/**
 * Comments were changed. `esd/code/write-comments` writes them, unless they have to wait until the file is saved.
 */
has_new_comments: boolean, };

export type ApplyEsdCode = { 
/**
 * Whose history gets the step.
 */
view: number, file: number, text: string, 
/**
 * Of the document, when the text was typed.
 */
version: number, 
/**
 * It was typed over the script that this view applied just before, too.
 */
follows: boolean, };

/**
 * There are no `docs`, as it changes with the view as well.
 */
export type EsdCallers = { version: number, machine: string, isSub: boolean, found: number, };

export type EsdCodeMachine = { 
/**
 * The ID in the game.
 */
id: string, 
/**
 * In the script.
 */
name: string, 
/**
 * What the user calls it.
 */
alias: string | null, line: number, 
/**
 * The line and the ID of each state.
 */
states: Array<[number, string]>, };

export type EsdCodeProblem = { line: number, column: number, message: string, };

export type EsdCodeState = "Applied" | "Unchanged" | "Refused";

/**
 * The file that a view shows, as a script.
 */
export type EsdCodeText = { 
/**
 * Of the document.
 */
version: number, file: number, name: string, text: string, machines: Array<EsdCodeMachine>, 
/**
 * Why the script doesn't give this very file back, so that it is only to be read.
 */
inexact: string | null, warnings: Array<EsdCodeProblem>, };

/**
 * One that has a name of its own.
 */
export type EsdCodeWord = { name: string, 
/**
 * `GiveSpEffect(effect, [mode])` and what the catalogue says of it.
 */
signature: string, };

/**
 * What the scripts of a kind are written with.
 */
export type EsdCodeWords = { commands: Array<EsdCodeWord>, functions: Array<EsdCodeWord>, };

/**
 * What a view found last.
 */
export type EsdSearchState = { 
/**
 * For the list `esd/search`. Each search has another.
 */
run: number, value: string, found: number, 
/**
 * The binders and loose files that were looked through.
 */
files: number, };

/**
 * Where Ctrl and a click on the name of a machine or the number after `goto` lead.
 */
export type FollowEsdCode = { view: number, machine: string, state: string | null, };

/**
 * A word of a line that the mouse rests on.
 */
export type HoverEsdCode = { file: number, 
/**
 * The whole line, as it is typed.
 */
line: string, 
/**
 * Where the word is, in UTF-16 units.
 */
start: number, end: number, };

export type OfEsdCode = { file: number, };

export type OfEsdView = { view: number, };

export type RunEsdSearch = { view: number, 
/**
 * A whole number, as text.
 */
value: string, 
/**
 * Only where the value is an event flag.
 */
flagsOnly: boolean, 
/**
 * Or else only the binder or file that the view shows.
 */
allFiles: boolean, };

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
 * The machine and the state that the caret is in.
 */
export type SelectEsdCode = { view: number, file: number, 
/**
 * What the script calls it.
 */
machine: string, 
/**
 * The ID in the game. Null beside the states, and for one that has none yet.
 */
state: string | null, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'esd/search/run': 'task',
  'esd/search/state': 'query',
  'esd/search/asked': 'query',
  'esd/search/take': 'edit',
  'esd/callers': 'query',
  'esd/code/words': 'query',
  'esd/code/text': 'query',
  'esd/code/apply': 'edit',
  'esd/code/write-comments': 'task',
  'esd/code/select': 'edit',
  'esd/code/follow': 'edit',
  'esd/code/hover': 'query',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'esd/search/state': { args: OfEsdView; result: EsdSearchState | null }
    'esd/search/asked': { args: null; result: string | null }
    'esd/search/take': { args: null; result: string | null }
    'esd/callers': { args: OfEsdView; result: EsdCallers | null }
    'esd/code/words': { args: OfEsdView; result: EsdCodeWords | null }
    'esd/code/text': { args: OfEsdView; result: EsdCodeText | null }
    'esd/code/apply': { args: ApplyEsdCode; result: AppliedEsdCode }
    'esd/code/select': { args: SelectEsdCode; result: null }
    'esd/code/follow': { args: FollowEsdCode; result: null }
    'esd/code/hover': { args: HoverEsdCode; result: ScriptHover | null }
  }
  interface ProjectTasks {
    'esd/search/run': { args: RunEsdSearch; result: EsdSearchState }
    'esd/code/write-comments': { args: OfEsdCode; result: null }
  }
}
