// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { DocId } from '../contract'

export type AppliedLuaScript = { state: AppliedLuaState, 
/**
 * Of the script, afterwards.
 */
revision: number, };

export type AppliedLuaState = "Applied" | "Unchanged";

export type ApplyLuaScript = { script: number, text: string, 
/**
 * Of the script, when the text was typed.
 */
revision: number, 
/**
 * It was typed over the text that was applied just before, too.
 */
follows: boolean, };

export type DeleteLuaScript = { script: number, constants: boolean, };

export type FoldLuaResults = { 
/**
 * The row of a script. Null for all.
 */
row: number | null, open: boolean, };

export type GoToLuaDefinition = { 
/**
 * Where the name is.
 */
script: number, name: string, };

/**
 * A word of a line that the mouse rests on.
 */
export type HoverLua = { 
/**
 * The whole line, as it is typed.
 */
line: string, 
/**
 * In UTF-16 units, as `end`.
 */
start: number, end: number, };

/**
 * The groups of the list, in their order.
 */
export type LuaBinderKind = "Battle" | "Logic" | "Common" | "Map" | "Other";

/**
 * What deleting a script does.
 */
export type LuaDeleteState = { refusal: string | null, 
/**
 * What becomes of its file.
 */
hint: string, 
/**
 * The goals of the binder's table that go with it.
 */
goals: Array<string>, 
/**
 * The constants that can go too.
 */
constants: Array<string>, 
/**
 * Whether they usually should: another map can use those of the game.
 */
suggestsConstants: boolean, };

/**
 * A line to show.
 */
export type LuaJump = { script: number, 
/**
 * From 1.
 */
line: number, 
/**
 * Each jump has another, so that the same line can be shown again.
 */
number: number, };

export type LuaOutline = { 
/**
 * Without a syntax error. Otherwise the rest is empty.
 */
isValid: boolean, definitions: Array<LuaOutlineDefinition>, spEffects: Array<LuaOutlineReference>, animations: Array<LuaOutlineReference>, 
/**
 * The character that the goal of the script is for: `c4300`.
 */
character: string | null, };

export type LuaOutlineDefinition = { name: string, 
/**
 * From 1.
 */
line: number, isFunction: boolean, isTopLevel: boolean, };

export type LuaOutlineOf = { script: number, 
/**
 * Leaves out what doesn't match, by name or ID.
 */
text: string, exact: boolean, };

export type LuaOutlineReference = { 
/**
 * As text because it has 64 bits.
 */
id: string, 
/**
 * Of the row of SpEffectParam, or `a000_003004` of an animation.
 */
name: string, uses: Array<LuaOutlineUse>, };

export type LuaOutlineUse = { line: number, call: string, };

/**
 * What a new script would add.
 */
export type LuaPlanState = { 
/**
 * Why it can't be made.
 */
refusal: string | null, adds: Array<string>, 
/**
 * No goal of the original was found, so that only the script is copied.
 */
withoutGoal: boolean, };

/**
 * A place in a script that makes it unusable.
 */
export type LuaScriptProblem = { 
/**
 * From 0, as `column`, which counts UTF-16 units.
 */
line: number, column: number, message: string, };

export type LuaScriptText = { script: number, 
/**
 * `430000_battle / 430000_battle.lua`
 */
title: string, 
/**
 * Goes up with every change of the text.
 */
revision: number, text: string, 
/**
 * The binder has it as compiled Lua.
 */
isBytecode: boolean, isUnsaved: boolean, 
/**
 * The decompiler left something out, so that a change can't be saved.
 */
isIncomplete: boolean, 
/**
 * The first is why it can't be saved.
 */
problems: Array<LuaScriptProblem>, };

export type LuaSearch = { text: string, 
/**
 * A term has to be the whole text.
 */
exact: boolean, };

/**
 * What was found last. It grows while the search runs.
 */
export type LuaSearchState = { 
/**
 * For the list `lua/search`. Each search has another.
 */
run: number, lines: number, scripts: number, 
/**
 * There are more, but the search stopped.
 */
truncated: boolean, };

export type LuaSuggestion = { name: string, kind: LuaSuggestionKind, detail: string, };

export type LuaSuggestionKind = "Method" | "Function" | "Constant";

/**
 * There are no `docs`: it changes with the view as well as with the files.
 */
export type LuaViewPanel = { version: number, container: ShownLuaContainer | null, script: ShownLuaScript | null, search: LuaSearch, jump: LuaJump | null, };

export type NewLuaScript = { of: NewLuaScriptOf, 
/**
 * Of the goal, as it is typed.
 */
id: string, 
/**
 * The start of the names in it. A copy keeps its own.
 */
name: string, };

export type NewLuaScriptKind = "Battle" | "Logic";

/**
 * What a new script is made from.
 */
export type NewLuaScriptOf = { 
/**
 * The script to copy. Null for one that only waits.
 */
copyOf: number | null, kind: NewLuaScriptKind, 
/**
 * The map's binder that it goes into. Null for a binder of its own.
 */
into: DocId | null, };

export type OfLuaBinder = { container: DocId, };

export type OfLuaScript = { script: number, };

export type RunLuaSearch = { text: string, 
/**
 * A part of the names of the binders to look through. Empty for all.
 */
binder: string, matchCase: boolean, wholeWord: boolean, regex: boolean, battle: boolean, logic: boolean, common: boolean, other: boolean, };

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

export type ShowLuaLine = { script: number, 
/**
 * From 1.
 */
line: number, };

export type ShownLuaContainer = { container: DocId, name: string, kind: LuaBinderKind, 
/**
 * It has only one script, which has no row of its own in `lua/files`.
 */
isLeaf: boolean, 
/**
 * Whether its scripts are here. If not, `lua/view/open` reads them.
 */
read: boolean, 
/**
 * Why it couldn't be read.
 */
problem: string | null, };

export type ShownLuaScript = { script: number, name: string, kind: LuaBinderKind, 
/**
 * Whether it is text. If not, `lua/view/open` makes it one.
 */
read: boolean, 
/**
 * Why it couldn't be decompiled, with the decompiler's words.
 */
problem: string | null, };

export type UnfoldLuaFiles = { 
/**
 * A row of `lua/files`: a binder or the heading of a kind.
 */
row: number, open: boolean, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'lua/open': 'task',
  'lua/names/read': 'task',
  'lua/definition/go': 'task',
  'lua/view': 'query',
  'lua/view/open': 'task',
  'lua/view/search': 'edit',
  'lua/view/show-line': 'edit',
  'lua/files/unfold': 'edit',
  'lua/script': 'query',
  'lua/script/apply': 'edit',
  'lua/hover': 'query',
  'lua/suggest': 'query',
  'lua/new/prepare': 'task',
  'lua/new/id': 'query',
  'lua/new/plan': 'query',
  'lua/new/apply': 'edit',
  'lua/delete/plan': 'query',
  'lua/delete/apply': 'edit',
  'lua/search/run': 'task',
  'lua/search/state': 'query',
  'lua/search/clear': 'edit',
  'lua/search/fold': 'edit',
  'lua/outline': 'query',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'lua/view': { args: null; result: LuaViewPanel }
    'lua/view/search': { args: LuaSearch; result: null }
    'lua/view/show-line': { args: ShowLuaLine; result: null }
    'lua/files/unfold': { args: UnfoldLuaFiles; result: null }
    'lua/script': { args: OfLuaScript; result: LuaScriptText | null }
    'lua/script/apply': { args: ApplyLuaScript; result: AppliedLuaScript }
    'lua/hover': { args: HoverLua; result: ScriptHover | null }
    'lua/suggest': { args: OfLuaScript; result: Array<LuaSuggestion> }
    'lua/new/id': { args: NewLuaScriptOf; result: number }
    'lua/new/plan': { args: NewLuaScript; result: LuaPlanState }
    'lua/new/apply': { args: NewLuaScript; result: number }
    'lua/delete/plan': { args: OfLuaScript; result: LuaDeleteState }
    'lua/delete/apply': { args: DeleteLuaScript; result: null }
    'lua/search/state': { args: null; result: LuaSearchState | null }
    'lua/search/clear': { args: null; result: null }
    'lua/search/fold': { args: FoldLuaResults; result: null }
    'lua/outline': { args: LuaOutlineOf; result: LuaOutline | null }
  }
  interface ProjectTasks {
    'lua/open': { args: OfLuaBinder; result: null }
    'lua/names/read': { args: OfLuaScript; result: null }
    'lua/definition/go': { args: GoToLuaDefinition; result: null }
    'lua/view/open': { args: null; result: null }
    'lua/new/prepare': { args: NewLuaScriptOf; result: null }
    'lua/search/run': { args: RunLuaSearch; result: LuaSearchState | null }
  }
}
