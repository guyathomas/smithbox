// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { ChangedIds, Changes, DocId, Reveal } from '../contract'

/**
 * The values to pick from, as far as they were asked for.
 */
export type Choices = { choices: Array<PickChoice>, 
/**
 * Of all that the search finds.
 */
count: number, };

export type CollapseEmevdBlock = { view: number, 
/**
 * The line that heads the block. Null for all blocks of the event.
 */
line: number | null, collapsed: boolean, };

export type EmevdArgProperties = { offset: number, name: string, japaneseName: string | null, 
/**
 * `u8`, `s32`, `f32`
 */
type: string, size: number, 
/**
 * Null for a decimal.
 */
range: EmevdIntRange | null, 
/**
 * Null for a decimal that is infinite or no number.
 */
value: number | null, 
/**
 * As it is typed, with all digits of a decimal.
 */
text: string, 
/**
 * The key of the list that its values are from, when it has any. `emevd/catalog` has the list.
 */
enum: string | null, enumName: string | null, 
/**
 * The name of the value there.
 */
valueName: string | null, optional: boolean, inferred: boolean, role: "None" | "Entity" | "EventFlag" | "Param" | "Text" | "MapId" | "MapPart", roleName: string | null, roleSource: string | null, 
/**
 * What it refers to.
 */
refers: string | null, 
/**
 * Why the game ignores the event flag that it is. The first line says it in short.
 */
warning: string | null, link: EmevdRoleLink | null, 
/**
 * Of an event flag: the search in the talk scripts.
 */
talkLink: EmevdRoleLink | null, 
/**
 * The list to pick a value from, for a role that has one.
 */
pick: EmevdPick | null, 
/**
 * The parameter of the event that sets it: `X0_4`.
 */
slot: string | null, 
/**
 * The first byte of that parameter.
 */
slotSource: number | null, 
/**
 * What a new parameter for it would be called.
 */
newSlot: string, };

/**
 * How an instruction is shown.
 */
export type EmevdBlockKind = "Condition" | "Wait" | "Skip" | "End" | "Goto" | "Label" | "ControlFlow" | "Call" | "Command" | "Unknown";

export type EmevdChoicesOf = { line: number, offset: number, search: string, exact: boolean, 
/**
 * The first one that is wanted, and how many.
 */
first: number, count: number, };

export type EmevdEventProperties = { version: number, event: number, id: number, name: string | null, rest: "Default" | "Restart" | "End" | "Unknown3", lineCount: number, parameters: Array<EmevdParameter>, };

export type EmevdEventSlot = { source: number, size: number, 
/**
 * `X0_4`
 */
name: string, };

/**
 * An instruction to put after the selected lines, or around them.
 */
export type EmevdInstructionInView = { view: number, bank: number, id: number, };

export type EmevdIntRange = { least: number, most: number, };

/**
 * What is known of the instruction.
 */
export type EmevdLayout = { name: string | null, japaneseName: string | null, class: string | null, confidence: string | null, source: string | null, exe: string | null, nameSource: string | null, 
/**
 * How many of the game's lines are one.
 */
uses: number, warnings: string | null, };

/**
 * There are no `docs`, as names come from many editors.
 */
export type EmevdLineProperties = { version: number, line: number, 
/**
 * Its number in the event.
 */
index: number, 
/**
 * `2003[66]`
 */
key: string, kind: EmevdBlockKind, layer: number | null, layout: EmevdLayout | null, 
/**
 * Why no layout fits the bytes.
 */
problem: string | null, starts: StartedEmevdEvent | null, args: Array<EmevdArgProperties>, raw: string, 
/**
 * The parameters that the event has.
 */
slots: Array<EmevdEventSlot>, };

/**
 * What a parameter of the event writes over.
 */
export type EmevdParameter = { 
/**
 * `X0_4`
 */
slot: string, 
/**
 * The number of the line in the file.
 */
index: number, 
/**
 * Null when there is no such line.
 */
line: number | null, lineName: string | null, 
/**
 * The byte of the line's arguments.
 */
target: number, 
/**
 * Null when no argument begins there.
 */
arg: string | null, };

/**
 * The list that a value can be picked from.
 */
export type EmevdPick = { 
/**
 * Such as the name of the param.
 */
title: string, 
/**
 * Why there is no list, as long as the editor that has it hasn't loaded it.
 */
unavailable: string | null, 
/**
 * The map to open in the Map Editor for it.
 */
loadMap: string | null, 
/**
 * Which entry the value is.
 */
current: number, };

/**
 * What a value leads to in another editor.
 */
export type EmevdRoleLink = { 
/**
 * For `navigate`, one after the other.
 */
commands: Array<string>, tip: string, };

export type EmevdRowKind = "Line" | "Else" | "Case" | "Default" | "End";

export type EmevdScriptView = { event: number, id: number, name: string | null, rest: "Default" | "Restart" | "End" | "Unknown3", comment: string | null, 
/**
 * The parameters of the event: `X0_4`.
 */
slots: Array<string>, undecodedLines: number, badParams: number, 
/**
 * Jumps past the end of the event, or to a label that isn't there.
 */
brokenJumps: number, lines: Array<EmevdViewLine>, rows: Array<EmevdViewRow>, 
/**
 * The jumps that no block shows. They name lines.
 */
brackets: Array<EmevdSpan>, laneCount: number, 
/**
 * The lines that the search finds, also those in collapsed blocks. Null without a search.
 */
matches: Array<number> | null, };

export type EmevdSearch = { text: string, 
/**
 * A term has to be the whole text.
 */
exact: boolean, };

export type EmevdSearched = "Files" | "Events" | "Script";

/**
 * A skip or goto, drawn as a bracket in the margin.
 */
export type EmevdSpan = { from: number, 
/**
 * The last line skipped, or the line of the label that a goto lands on.
 */
to: number, lane: number, isGoto: boolean, 
/**
 * It runs past the end of the event, or there is no such label after the goto.
 */
broken: boolean, };

export type EmevdViewArg = { 
/**
 * Of the argument in the line, which is that of the call for one shown as its event. Null for a value that the event fixes.
 */
offset: number | null, name: string, 
/**
 * The value, or `X0_4`.
 */
text: string, 
/**
 * A parameter of the event sets it.
 */
slot: boolean, 
/**
 * What it refers to.
 */
refers: string | null, };

export type EmevdViewLine = { line: number, 
/**
 * `2003[66]`
 */
key: string, name: string, 
/**
 * Whether the layouts have a name for it. If not, `name` is the key.
 */
hasName: boolean, class: string | null, confidence: string | null, kind: EmevdBlockKind, bank: number, isCap: boolean, layer: number | null, 
/**
 * How many blocks it leaves.
 */
exits: number | null, 
/**
 * Null when no layout fits the bytes.
 */
args: Array<EmevdViewArg> | null, 
/**
 * The bytes, when there are no `args`.
 */
raw: string, starts: StartedEmevdEvent | null, 
/**
 * Set for a call that is shown as what its event does. The name, kind and arguments are that instruction's then.
 */
call: InlinedEmevdCall | null, comment: string | null, };

/**
 * What a view shows. There are no `docs`: it changes with the view as well as with the files.
 */
export type EmevdViewPanel = { version: number, file: ShownEmevdFile | null, event: number | null, 
/**
 * The selected lines, in the order of the event. None of them: the header of the event is selected.
 */
lines: Array<number>, 
/**
 * The line that the properties are of.
 */
active: number | null, fileSearch: EmevdSearch, eventSearch: EmevdSearch, scriptSearch: EmevdSearch, canGoBack: boolean, 
/**
 * How many lines were copied.
 */
copied: number, };

export type EmevdViewRow = { 
/**
 * The search doesn't find it.
 */
dimmed: boolean, kind: EmevdRowKind, 
/**
 * The line, or that of the block that the row belongs to.
 */
line: number, depth: number, 
/**
 * Of the row that heads a block, the row of its foot.
 */
endRow: number | null, 
/**
 * The row of the line that evaluates this condition.
 */
conditionOf: number | null, isSwitch: boolean, 
/**
 * Of the row that heads a collapsed block, how many lines it hides. They have no rows.
 */
hidden: number | null, };

export type FollowEmevdCall = { view: number, line: number, };

export type InlinedEmevdCall = { 
/**
 * `2000[00]`, of the line itself.
 */
key: string, name: string, };

export type JumpInEmevdView = { view: number, 
/**
 * An event or a line.
 */
to: number, };

export type OfEmevdEvent = { event: number, };

export type OfEmevdLine = { line: number, };

export type OfEmevdView = { view: number, };

export type OpenEmevdViews = { views: Array<number>, active: number, };

/**
 * A value to pick.
 */
export type PickChoice = { 
/**
 * What the edit sends.
 */
value: string, label: string, 
/**
 * The tooltip. Often empty.
 */
help: string, };

export type PickEmevdValue = { view: number, line: number, offset: number, value: number, };

export type SearchInEmevdView = { view: number, list: EmevdSearched, search: EmevdSearch, };

export type SelectEmevdBy = "One" | "Toggle" | "Range";

export type SelectEmevdEvent = { view: number, event: number, };

export type SelectEmevdFile = { view: number, file: number, };

export type SelectEmevdLine = { view: number, 
/**
 * Null for the header of the event.
 */
line: number | null, how: SelectEmevdBy, };

export type SelectEmevdLines = { view: number, lines: Array<number>, };

export type ShowEmevdScript = { view: number, 
/**
 * As nested blocks, instead of one line after the other with brackets.
 */
nested: boolean, 
/**
 * Calls of the MustSub events of Dark Souls II as what these events do.
 */
inline: boolean, };

export type ShownEmevdFile = { file: number, name: string, 
/**
 * Whether its events are here. If not, `emevd/view/open-file` reads them.
 */
read: boolean, 
/**
 * Why it couldn't be read.
 */
problem: string | null, };

/**
 * The event that a line starts.
 */
export type StartedEmevdEvent = { 
/**
 * Null when there is no such event.
 */
event: number | null, 
/**
 * Its ID and name.
 */
label: string, 
/**
 * When it is in another file.
 */
file: string | null, };

export type StepEmevdSelection = { view: number, down: boolean, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'emevd/views': 'query',
  'emevd/view/open': 'edit',
  'emevd/view/close': 'edit',
  'emevd/view/activate': 'edit',
  'emevd/view/search': 'edit',
  'emevd/view/select-file': 'edit',
  'emevd/view/select-event': 'edit',
  'emevd/view/select-line': 'edit',
  'emevd/view/select-lines': 'edit',
  'emevd/view/jump': 'edit',
  'emevd/view/back': 'edit',
  'emevd/view/collapse': 'edit',
  'emevd/view/open-file': 'task',
  'emevd/view': 'query',
  'emevd/view/script': 'query',
  'emevd/view/follow': 'edit',
  'emevd/line': 'query',
  'emevd/event/details': 'query',
  'emevd/choices': 'query',
  'emevd/pick': 'edit',
  'emevd/view/read-map': 'task',
  'emevd/selection/can-wrap': 'query',
  'emevd/selection/copy': 'edit',
  'emevd/selection/cut': 'edit',
  'emevd/selection/paste': 'edit',
  'emevd/selection/insert': 'edit',
  'emevd/selection/delete': 'edit',
  'emevd/selection/duplicate': 'edit',
  'emevd/selection/step': 'edit',
  'emevd/selection/wrap': 'edit',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'emevd/views': { args: null; result: OpenEmevdViews }
    'emevd/view/open': { args: null; result: number }
    'emevd/view/close': { args: OfEmevdView; result: null }
    'emevd/view/activate': { args: OfEmevdView; result: null }
    'emevd/view/search': { args: SearchInEmevdView; result: null }
    'emevd/view/select-file': { args: SelectEmevdFile; result: null }
    'emevd/view/select-event': { args: SelectEmevdEvent; result: null }
    'emevd/view/select-line': { args: SelectEmevdLine; result: null }
    'emevd/view/select-lines': { args: SelectEmevdLines; result: null }
    'emevd/view/jump': { args: JumpInEmevdView; result: null }
    'emevd/view/back': { args: OfEmevdView; result: null }
    'emevd/view/collapse': { args: CollapseEmevdBlock; result: null }
    'emevd/view': { args: OfEmevdView; result: EmevdViewPanel }
    'emevd/view/script': { args: ShowEmevdScript; result: EmevdScriptView | null }
    'emevd/view/follow': { args: FollowEmevdCall; result: null }
    'emevd/line': { args: OfEmevdLine; result: EmevdLineProperties }
    'emevd/event/details': { args: OfEmevdEvent; result: EmevdEventProperties }
    'emevd/choices': { args: EmevdChoicesOf; result: Choices }
    'emevd/pick': { args: PickEmevdValue; result: Changes | null }
    'emevd/selection/can-wrap': { args: OfEmevdView; result: boolean }
    'emevd/selection/copy': { args: OfEmevdView; result: number }
    'emevd/selection/cut': { args: OfEmevdView; result: Changes | null }
    'emevd/selection/paste': { args: OfEmevdView; result: Changes | null }
    'emevd/selection/insert': { args: EmevdInstructionInView; result: Changes | null }
    'emevd/selection/delete': { args: OfEmevdView; result: Changes | null }
    'emevd/selection/duplicate': { args: OfEmevdView; result: Changes | null }
    'emevd/selection/step': { args: StepEmevdSelection; result: Changes | null }
    'emevd/selection/wrap': { args: EmevdInstructionInView; result: Changes | null }
  }
  interface ProjectTasks {
    'emevd/view/open-file': { args: OfEmevdView; result: null }
    'emevd/view/read-map': { args: OfEmevdView; result: null }
  }
}
