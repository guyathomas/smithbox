// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { ChangedIds, Changes, DocId, Reveal, VanillaStatus } from '../contract'

export type AddEmevdEvent = { view: number, file: number, 
/**
 * Null for the end of the file.
 */
after: number | null, 
/**
 * Null for the next one that is free.
 */
id: number | null, rest: "Default" | "Restart" | "End" | "Unknown3", };

export type CheckEmevdId = { file: number, 
/**
 * The event that is to get the ID. Null for a new one.
 */
event: number | null, id: number, };

export type EditEmevdEvent = { view: number, event: number, };

export type EditEmevdLines = { view: number, 
/**
 * Of one event. The head of a block stands for the whole block.
 */
lines: Array<number>, };

export type EmevdArg = { offset: number, name: string, 
/**
 * `u8`, `s32`, `f32`
 */
type: string, 
/**
 * Null for a decimal that is infinite or no number.
 */
value: number | null, 
/**
 * The name of the value, when it is one of a list.
 */
valueName: string | null, role: "None" | "Entity" | "EventFlag" | "Param" | "Text" | "MapId" | "MapPart", 
/**
 * The param that it is a row of.
 */
param: string | null, 
/**
 * The parameter of the event that is written over the value when the event starts.
 */
slot: EmevdSlot | null, };

export type EmevdArgChange = { line: number, offset: number, value: EmevdNewValue, };

export type EmevdArgDef = { offset: number, name: string, type: string, default: number, 
/**
 * The key of the list that its values are from.
 */
enum: string | null, optional: boolean, role: "None" | "Entity" | "EventFlag" | "Param" | "Text" | "MapId" | "MapPart", 
/**
 * What the role refers to: a param, kinds of entities.
 */
roleType: string | null, };

/**
 * How an instruction is shown.
 */
export type EmevdBlockKind = "Condition" | "Wait" | "Skip" | "End" | "Goto" | "Label" | "ControlFlow" | "Call" | "Command" | "Unknown";

/**
 * The instructions of the game.
 */
export type EmevdCatalog = { game: string, classes: Array<EmevdClass>, enums: Array<EmevdEnum>, };

export type EmevdClass = { bank: number, name: string, instructions: Array<EmevdInstruction>, };

/**
 * An instruction with the parameters that write it, for the clipboard, templates, and new lines of any kind.
 */
export type EmevdClipLine = { bank: number, id: number, args: Array<number>, layer: number | null, params: Array<EmevdClipParam>, };

/**
 * A parameter of a [`ClipLine`].
 */
export type EmevdClipParam = { target: number, source: number, size: number, unkId: number, };

export type EmevdEnum = { key: string, name: string, values: Array<EmevdEnumValue>, };

export type EmevdEnumValue = { value: number, name: string | null, };

/**
 * An event with everything in it.
 */
export type EmevdEvent = { version: number, 
/**
 * Also those of the files whose events it can start. Null while one of them isn't read, when any change can be the one that does it.
 */
docs: Array<DocId> | null, file: number, info: EmevdEventInfo, lines: Array<EmevdLine>, 
/**
 * The nested view, with nothing collapsed. They name lines by their index.
 */
rows: Array<EmevdRow>, 
/**
 * The brackets of the flat view.
 */
spans: Array<EmevdSpan>, laneCount: number, 
/**
 * The event's parameters, by their first byte.
 */
slots: Array<EmevdSlot>, problems: Array<EmevdProblem>, };

export type EmevdEventInfo = { 
/**
 * Stays the same whatever happens to the event.
 */
event: number, id: number, 
/**
 * Its alias, or else the name that the game has for it.
 */
name: string | null, rest: "Default" | "Restart" | "End" | "Unknown3", lineCount: number, comment: string | null, vanilla: VanillaStatus, };

export type EmevdFile = { version: number, 
/**
 * Null as long as it isn't read, when any change can be the one that does it.
 */
docs: Array<DocId> | null, info: EmevdFileInfo, 
/**
 * In the order of the file.
 */
events: Array<EmevdEventInfo>, };

export type EmevdFileInfo = { file: number, path: string, 
/**
 * `m10_00_00_00`
 */
name: string, alias: string | null, 
/**
 * `common`, `common_func` and their like, whose events other files start.
 */
common: boolean, inProject: boolean, 
/**
 * Whether its events are here. If not, `emevd/read` reads them.
 */
read: boolean, 
/**
 * Why it couldn't be read.
 */
problem: string | null, eventCount: number | null, unsaved: boolean, vanilla: VanillaStatus, };

/**
 * All event files. There are no `docs`, so that a page asks again after any change: reading a file opens a document that the last
 * answer couldn't name.
 */
export type EmevdFiles = { version: number, 
/**
 * `common` and `common_func`, then the others by name.
 */
files: Array<EmevdFileInfo>, };

export type EmevdInstruction = { id: number, 
/**
 * `2003[66]`
 */
key: string, name: string, args: Array<EmevdArgDef>, 
/**
 * The last argument can be there any number of times.
 */
repeats: boolean, 
/**
 * How many of the game's lines are one.
 */
uses: number, 
/**
 * `"Certain"` and the like: how well its layout is known.
 */
confidence: string | null, warnings: string | null, 
/**
 * Whether it can wrap other lines, with a skip or a goto.
 */
wraps: EmevdWrap | null, };

export type EmevdLine = { 
/**
 * Stays the same when the line is moved.
 */
line: number, bank: number, id: number, 
/**
 * `Set Event Flag`, or `2003[66]` when the layouts don't have it.
 */
name: string, kind: EmevdBlockKind, 
/**
 * It ends the event without a condition, so that nothing after it runs.
 */
isCap: boolean, layer: number | null, 
/**
 * All arguments, as the file has them.
 */
bytes: Array<number>, 
/**
 * Null when no layout fits the bytes.
 */
args: Array<EmevdArg> | null, comment: string | null, };

/**
 * Where new or moved lines go.
 */
export type EmevdLinePlace = "Top" | { "After": number } | { "Row": { kind: EmevdRowKind, line: number, } };

/**
 * A value for an argument.
 */
export type EmevdNewValue = { "Int": number } | { "Float": number } | { "Bytes": Array<number> };

export type EmevdProblem = { kind: EmevdProblemKind, 
/**
 * The index of the line. Null for the event itself.
 */
line: number | null, 
/**
 * In the user's language.
 */
text: string, 
/**
 * `label 3`, `4/12`
 */
detail: string, };

export type EmevdProblemKind = "SkipPastEnd" | "GotoNoLabel" | "ParamNoInstruction" | "ParamNotOnArg" | "Undecoded" | "CallTooFewArgs" | "UnallocatedFlag" | "OwnFlagUnallocated" | "OwnFlagShared";

/**
 * A row of the nested view: a line, or what a block needs besides its lines.
 */
export type EmevdRow = { kind: EmevdRowKind, 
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

export type EmevdRowKind = "Line" | "Else" | "Case" | "Default" | "End";

export type EmevdSlot = { source: number, size: number, 
/**
 * `X0_4`
 */
name: string, };

export type EmevdSlotChoice = "None" | { "At": number } | "New";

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

export type EmevdWrap = "Skip" | "Goto";

export type InsertEmevdLines = { view: number, event: number, place: EmevdLinePlace, lines: NewEmevdLines, };

export type MoveEmevdLines = { view: number, lines: Array<number>, place: EmevdLinePlace, };

export type NewEmevdLines = { "Copied": Array<EmevdClipLine> } | { "Instruction": { bank: number, id: number, } };

export type OfEmevdEvent = { event: number, };

export type OfEmevdFile = { file: number, };

export type OfEmevdFiles = { files: Array<number>, };

/**
 * Lines of one event, in any order.
 */
export type OfEmevdLines = { lines: Array<number>, };

export type SetEmevdArgs = { view: number, 
/**
 * All of them are one step to undo. Those that change nothing are left out.
 */
changes: Array<EmevdArgChange>, };

export type SetEmevdEventId = { view: number, event: number, id: number, 
/**
 * Also in the lines of the file that start the event.
 */
updateCalls: boolean, };

export type SetEmevdRest = { view: number, events: Array<number>, rest: "Default" | "Restart" | "End" | "Unknown3", };

export type SetEmevdSlot = { view: number, line: number, 
/**
 * Of the argument.
 */
offset: number, slot: EmevdSlotChoice, };

/**
 * A comment of an event or line, or an alias of a file or event. An empty text takes it away.
 */
export type SetEmevdText = { item: number, text: string, };

export type StepEmevdLines = { view: number, lines: Array<number>, down: boolean, };

export type SuggestEmevdId = { file: number, 
/**
 * The event that the new one comes after.
 */
after: number | null, };

/**
 * An ID that no event of the file has.
 */
export type SuggestedEmevdId = { id: number, };

export type WrapEmevdLines = { view: number, 
/**
 * Next to each other in one block.
 */
lines: Array<number>, bank: number, id: number, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'emevd/files': 'query',
  'emevd/file': 'query',
  'emevd/event': 'query',
  'emevd/catalog': 'query',
  'emevd/lines/copy': 'query',
  'emevd/event/suggest-id': 'query',
  'emevd/event/check-id': 'query',
  'emevd/event/calls': 'query',
  'emevd/args/set': 'edit',
  'emevd/slot/set': 'edit',
  'emevd/lines/insert': 'edit',
  'emevd/lines/delete': 'edit',
  'emevd/lines/duplicate': 'edit',
  'emevd/lines/step': 'edit',
  'emevd/lines/move': 'edit',
  'emevd/lines/wrap': 'edit',
  'emevd/event/add': 'edit',
  'emevd/event/duplicate': 'edit',
  'emevd/event/delete': 'edit',
  'emevd/event/set-id': 'edit',
  'emevd/event/set-rest': 'edit',
  'emevd/read': 'task',
  'emevd/comment/set': 'task',
  'emevd/alias/set': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'emevd/files': { args: null; result: EmevdFiles }
    'emevd/file': { args: OfEmevdFile; result: EmevdFile }
    'emevd/event': { args: OfEmevdEvent; result: EmevdEvent }
    'emevd/catalog': { args: null; result: EmevdCatalog }
    'emevd/lines/copy': { args: OfEmevdLines; result: Array<EmevdClipLine> }
    'emevd/event/suggest-id': { args: SuggestEmevdId; result: SuggestedEmevdId }
    'emevd/event/check-id': { args: CheckEmevdId; result: string | null }
    'emevd/event/calls': { args: OfEmevdEvent; result: number }
    'emevd/args/set': { args: SetEmevdArgs; result: Changes | null }
    'emevd/slot/set': { args: SetEmevdSlot; result: Changes | null }
    'emevd/lines/insert': { args: InsertEmevdLines; result: Changes | null }
    'emevd/lines/delete': { args: EditEmevdLines; result: Changes | null }
    'emevd/lines/duplicate': { args: EditEmevdLines; result: Changes | null }
    'emevd/lines/step': { args: StepEmevdLines; result: Changes | null }
    'emevd/lines/move': { args: MoveEmevdLines; result: Changes | null }
    'emevd/lines/wrap': { args: WrapEmevdLines; result: Changes | null }
    'emevd/event/add': { args: AddEmevdEvent; result: Changes | null }
    'emevd/event/duplicate': { args: EditEmevdEvent; result: Changes | null }
    'emevd/event/delete': { args: EditEmevdEvent; result: Changes | null }
    'emevd/event/set-id': { args: SetEmevdEventId; result: Changes | null }
    'emevd/event/set-rest': { args: SetEmevdRest; result: Changes | null }
  }
  interface ProjectTasks {
    'emevd/read': { args: OfEmevdFiles; result: number }
    'emevd/comment/set': { args: SetEmevdText; result: null }
    'emevd/alias/set': { args: SetEmevdText; result: null }
  }
}
