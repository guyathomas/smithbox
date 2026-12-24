// Written by the tests of the Rust crate; UPDATE_BINDINGS=1 cargo test -p <crate> updates it.

import type { DocId } from '../contract'

/**
 * How a condition is shown in the code view.
 */
export type BranchLook = { flow: Flow, label: Label, };

export type CheckEsdName = { of: EsdNameFor, name: string, first: string | null, };

export type CheckEsdText = { of: OfEsdExpression, 
/**
 * Null for the text that it has.
 */
text: string | null, };

export type CheckedEsdName = { 
/**
 * Why it can't be used.
 */
refusal: string | null, firstRefusal: string | null, 
/**
 * Other binders have an ESD of this name.
 */
warning: string | null, };

export type CheckedEsdText = { text: string, 
/**
 * How many bytes it makes.
 */
size: number | null, isSame: boolean, 
/**
 * Why it is no expression, and where, in UTF-16 units.
 */
problem: string | null, position: number, };

/**
 * One of the lists of a state or condition that hold commands.
 */
export type CommandList = "Entry" | "During" | "Exit" | "Pass";

export type DeleteEsdContainer = { view: number, container: DocId, };

export type DeleteEsdFile = { view: number, file: number, };

export type EditOfEsdBlock = { view: number, 
/**
 * Null for the selected one.
 */
block: EsdBlockAt | null, edit: EsdBlockEdit, };

export type EditOfEsdMachine = { view: number, edit: EsdMachineEdit, };

export type EsdArgDetails = { name: string, 
/**
 * `int · EventFlag`. Null when the catalogue hasn't the argument.
 */
what: string | null, comment: string | null, isOptional: boolean, canRemove: boolean, 
/**
 * When all of it is one value.
 */
value: EsdValue | null, expression: EsdExpression, };

/**
 * A block where a state leads to it. A condition can be in several.
 */
export type EsdBlockAt = { 
/**
 * The id of a state, command or condition.
 */
block: number, 
/**
 * The ID of the state in the game, as text because it has 64 bits.
 */
state: string, };

/**
 * What is done with a block. What it adds is selected afterwards.
 */
export type EsdBlockEdit = { "kind": "AddState" } | { "kind": "Duplicate" } | { "kind": "Delete" } | { "kind": "MoveUp" } | { "kind": "MoveDown" } | { "kind": "InsertStateAfter" } | { "kind": "AddBranch" } | { "kind": "InsertCall", machine: string, } | { "kind": "RemoveStep" } | { "kind": "AddTransition" } | { "kind": "AddCommand", command: NewEsdCommand, place: EsdCommandPlace, } | { "kind": "MoveTo", to: EsdBlockAt, } | { "kind": "MakeUnique" } | { "kind": "SetAlways" } | { "kind": "SetNever" } | { "kind": "SetTarget", state: string | null, } | { "kind": "AddSubcondition" } | { "kind": "SetText", arg: number | null, text: string, } | { "kind": "SetValue", arg: number | null, path: Array<number>, text: string, } | { "kind": "PutExpression", arg: number | null, path: Array<number> | null, expression: NewEsdExpression, } | { "kind": "ChangeCommand", bank: number, id: number, } | { "kind": "SetMachine", machine: string, } | { "kind": "AddArgument" } | { "kind": "RemoveArgument", arg: number, } | { "kind": "FixArguments" };

export type EsdBlockRow = { depth: number, 
/**
 * The ID of its state in the game.
 */
state: string | null, 
/**
 * The id of the state, command or condition. Null for what can't be selected.
 */
block: number | null, tip: string, comment: string | null, hasProblem: boolean, 
/**
 * The search doesn't find it.
 */
dimmed: boolean, } & ({ "kind": "Function", title: string, args: number, } | { "kind": "State", name: string | null, isStart: boolean, isUnreached: boolean, 
/**
 * Only in the code.
 */
step: StepLook | null, } | { "kind": "Section", list: CommandList, } | { "kind": "Command", name: string, style: EsdCommandStyle, 
/**
 * The machine that it runs.
 */
callee: string | null, isMissing: boolean, args: Array<EsdChip>, } | { "kind": "Condition", 
/**
 * Null when it is always taken, or its label says it.
 */
test: EsdChip | null, isAlways: boolean, target: string | null, isMissing: boolean, hasSubconditions: boolean, 
/**
 * How many places have it.
 */
shared: number, endRow: number | null, 
/**
 * What is in it is only shown at another place.
 */
isCut: boolean, 
/**
 * Only in the code.
 */
branch: BranchLook | null, } | { "kind": "ConditionEnd", startRow: number, });

/**
 * A machine that runs another one.
 */
export type EsdCaller = { machine: string, title: string, calls: number, };

/**
 * What the scripts of a kind can do. It stays as long as the view shows files of the same kind.
 */
export type EsdCatalog = { commands: Array<KnownEsdCall>, functions: Array<KnownEsdCall>, };

/**
 * A part of an expression.
 */
export type EsdChip = { look: EsdChipLook, 
/**
 * The function, the operator between the two that are inside, or the value.
 */
text: string, 
/**
 * What a value stands for: the name of an event flag, a row or a text.
 */
name: string | null, tip: string | null, 
/**
 * Where it is in the expression, for edits of it.
 */
path: Array<number>, inside: Array<EsdChip>, };

export type EsdChipLook = "Function" | "UnknownFunction" | "Operator" | "Literal" | "Enum" | "Arg" | "Register" | "Status" | "Undecoded";

export type EsdChoice = { 
/**
 * The ID in the game.
 */
id: string, label: string, };

/**
 * What transitions and calls can lead to. There are no `docs`, as it changes with the view as well.
 */
export type EsdChoices = { version: number, states: Array<EsdChoice>, machines: Array<EsdChoice>, 
/**
 * How many arguments the machine reads that the view shows.
 */
args: number, };

/**
 * A part of the bytecode.
 */
export type EsdCodeLine = { depth: number, op: string, text: string, };

export type EsdCommandDetails = { block: EsdBlockAt, what: EsdCommandWhat, name: string, bank: number, id: number, comment: string | null, 
/**
 * How many arguments there should be, when there aren't.
 */
countWarning: string | null, args: Array<EsdArgDetails>, 
/**
 * What an argument that is added is called: null when none can be, empty when it has no name.
 */
nextArg: string | null, isFirst: boolean, isLast: boolean, };

export type EsdCommandPlace = "Entry" | "During" | "Exit" | "Pass" | "Behind" | "Before";

export type EsdCommandStyle = "Known" | "Unknown" | "Call" | "Return";

export type EsdCommandWhat = { "kind": "Game" } | { "kind": "Call", machine: string, } | { "kind": "Return" } | { "kind": "Other" };

export type EsdConditionDetails = { block: EsdBlockAt, shared: number, target: string | null, test: EsdExpression, pass: Array<ListedEsdBlock>, subconditions: Array<ListedEsdBlock>, 
/**
 * Where it is among those beside it.
 */
isFirst: boolean, isLast: boolean, 
/**
 * Demon's Souls has either subconditions or a target with commands.
 */
canHoldConditions: boolean, canHoldCommands: boolean, };

/**
 * What the view has selected. There are no `docs`, as names come from many editors.
 */
export type EsdDetails = { version: number, } & ({ "kind": "Machine" } & EsdMachineDetails | { "kind": "State" } & EsdStateDetails | { "kind": "Condition" } & EsdConditionDetails | { "kind": "Command" } & EsdCommandDetails);

export type EsdEnumOption = { value: string, name: string, };

/**
 * The test of a condition or an argument of a command.
 */
export type EsdExpression = { 
/**
 * Null when the bytes aren't one expression.
 */
text: string | null, 
/**
 * Each value in it, unless it is only one.
 */
values: Array<EsdValue>, bytes: string, code: Array<EsdCodeLine>, };

export type EsdLinkTo = { "kind": "Editor", commands: Array<string>, } | { "kind": "Search", value: string, } | { "kind": "Machine", machine: string, };

export type EsdMachineDetails = { file: string, script: ScriptKind, format: string, isDes: boolean, 
/**
 * Why Demon's Souls can't hold it: the first of them.
 */
problems: Array<string>, problemCount: number, name: string | null, 
/**
 * `x0 name  (2147483647, 0x7FFFFFFF)`
 */
machine: string, isSub: boolean, stateCount: number, callers: Array<EsdCaller>, catalog: string | null, catalogSource: string | null, };

export type EsdMachineEdit = { "kind": "New" } | { "kind": "Duplicate", machine: string, } | { "kind": "Delete", machine: string, };

/**
 * What a name is asked for.
 */
export type EsdNameFor = { "kind": "DuplicateFile", file: number, } | { "kind": "RenameFile", file: number, } | { "kind": "NewFile", container: DocId, } | { "kind": "DuplicateContainer", container: DocId, } | { "kind": "NewBinder", container: DocId, };

/**
 * What a value leads to.
 */
export type EsdRoleLink = { to: EsdLinkTo, tip: string, };

export type EsdSearch = { text: string, 
/**
 * A term has to be the whole text.
 */
exact: boolean, };

export type EsdSearched = "Files" | "Machines" | "States";

export type EsdStateDetails = { block: EsdBlockAt, name: string | null, entry: number, 
/**
 * Null for Demon's Souls, which has none.
 */
during: number | null, exit: number, conditions: number, 
/**
 * The IDs of the states that lead here.
 */
reachedFrom: Array<string>, 
/**
 * Why these can't be done.
 */
deleteRefusal: string | null, branchRefusal: string | null, removeRefusal: string | null, };

/**
 * There are no `docs`, as names come from many editors.
 */
export type EsdStates = { version: number, 
/**
 * The ID in the game, and `x0 name`.
 */
machine: string, title: string, stateCount: number, called: number, unreached: number, 
/**
 * In the code: how many jumps couldn't be nested.
 */
rawJumps: number, hasCatalog: boolean, problemCount: number, 
/**
 * The first of them.
 */
problems: Array<string>, rows: Array<EsdBlockRow>, 
/**
 * The rows that the search finds. Null without a search.
 */
matches: Array<number> | null, };

/**
 * A value that can be edited.
 */
export type EsdValue = { path: Array<number>, 
/**
 * Where it is used: `GetEventFlag › flag`.
 */
label: string, 
/**
 * `flag (int)`
 */
what: string | null, comment: string | null, look: EsdValueLook, text: string, options: Array<EsdEnumOption>, 
/**
 * What it refers to.
 */
role: string | null, warning: string | null, links: Array<EsdRoleLink>, };

export type EsdValueLook = "Int" | "Bool" | "Float" | "Double" | "Text";

/**
 * What a view shows. There are no `docs`: it changes with the view as well as with the files.
 */
export type EsdViewPanel = { version: number, container: ShownEsdContainer | null, file: ShownEsdFile | null, 
/**
 * The ID in the game.
 */
machine: string | null, block: EsdBlockAt | null, fileSearch: EsdSearch, machineSearch: EsdSearch, stateSearch: EsdSearch, canGoBack: boolean, 
/**
 * Demon's Souls has no calls, no results and no commands that run while a state waits.
 */
isDes: boolean, };

/**
 * How the target of a transition is drawn.
 */
export type Flow = "None" | "Inline" | "Next" | "Forward" | "Repeat" | "Goto" | "Missing";

export type GoToEsdMachine = { view: number, 
/**
 * The ID in the game.
 */
machine: string, };

export type GoToEsdState = { view: number, 
/**
 * The ID in the game.
 */
state: string, };

export type KnownEsdCall = { 
/**
 * 0 for a function.
 */
bank: number, id: number, name: string, tip: string, 
/**
 * A file of the game itself uses it.
 */
seen: boolean, };

/**
 * The word that the block of a transition starts with.
 */
export type Label = "If" | "ElseIf" | "Else" | "When" | "Then" | "GoTo" | "CallDone";

/**
 * A block in a list, to go there.
 */
export type ListedEsdBlock = { block: EsdBlockAt, text: string, };

export type NewEsdCommand = { "kind": "Known", bank: number, id: number, } | { "kind": "Call", machine: string, withArgs: boolean, } | { "kind": "Return" };

export type NewEsdExpression = { "kind": "Function", id: number, } | { "kind": "Operator", op: number, } | { "kind": "Int" } | { "kind": "Float" } | { "kind": "Text" } | { "kind": "Arg", index: number, } | { "kind": "CallStatus" };

/**
 * The test of a condition, or an argument of a command.
 */
export type OfEsdExpression = { view: number, block: EsdBlockAt, arg: number | null, };

export type OfEsdValue = { of: OfEsdExpression, path: Array<number>, };

export type OfEsdView = { view: number, };

export type OpenEsdViews = { views: Array<number>, active: number, };

/**
 * What an ESD scripts. It gives the catalogue, and the group in the file list; the order is that of the groups.
 */
export type ScriptKind = "Talk" | "Chr" | "Menu" | "Event" | "AI" | "Other";

export type SearchInEsdView = { view: number, list: EsdSearched, search: EsdSearch, };

export type SelectEsdBlock = { view: number, 
/**
 * Null for none: the properties are those of the machine.
 */
block: EsdBlockAt | null, };

export type ShowEsdStates = { view: number, 
/**
 * As nested code, instead of one state after the other.
 */
code: boolean, 
/**
 * With the names of what the values stand for.
 */
names: boolean, };

export type ShownEsdContainer = { container: DocId, name: string, isBinder: boolean, 
/**
 * Whether its files are here. If not, `esd/view/open-container` reads them.
 */
read: boolean, 
/**
 * Why it couldn't be read.
 */
problem: string | null, alias: string, deleteRefusal: string | null, 
/**
 * What deleting it does.
 */
deleteTip: string, };

export type ShownEsdFile = { file: number, name: string, 
/**
 * Why it couldn't be read.
 */
problem: string | null, alias: string, deleteRefusal: string | null, };

/**
 * How a state is shown in the code view.
 */
export type StepLook = { 
/**
 * It is in the only transition that leads to it.
 */
inline: boolean, 
/**
 * A transition in its own block comes back to it.
 */
loopHead: boolean, 
/**
 * None of its transitions is always taken, so the machine waits for one.
 */
waits: boolean, 
/**
 * It has no transitions, so the machine stays there.
 */
stops: boolean, };

export type SuggestEsdName = { of: EsdNameFor, };

export type SuggestedEsdName = { name: string, 
/**
 * Of the first ESD in a new binder.
 */
first: string | null, 
/**
 * The ESD or container that it is about, and the binder of an ESD.
 */
source: string, binder: string, isTalk: boolean, };

export type UnfoldEsdFiles = { view: number, 
/**
 * A row of `esd/view-files`: a binder or the heading of a kind.
 */
row: number, open: boolean, };

export type UseEsdName = { view: number, of: EsdNameFor, name: string, first: string | null, };

/** What `$lib/api` needs to know to keep calls in order. */
export const kinds = {
  'esd/views': 'query',
  'esd/view': 'query',
  'esd/view/open': 'edit',
  'esd/view/close': 'edit',
  'esd/view/activate': 'edit',
  'esd/view/search': 'edit',
  'esd/view/select': 'edit',
  'esd/view/go-state': 'edit',
  'esd/view/go-machine': 'edit',
  'esd/view/back': 'edit',
  'esd/view/unfold': 'edit',
  'esd/view/open-container': 'task',
  'esd/view/states': 'query',
  'esd/details': 'query',
  'esd/value': 'query',
  'esd/text': 'query',
  'esd/choices': 'query',
  'esd/catalog': 'query',
  'esd/block/edit': 'edit',
  'esd/machine/edit': 'edit',
  'esd/name/suggest': 'query',
  'esd/name/check': 'query',
  'esd/name/use': 'task',
  'esd/file/delete': 'edit',
  'esd/container/delete': 'task',
} as const

declare module '$lib/api' {
  interface ProjectCommands {
    'esd/views': { args: null; result: OpenEsdViews }
    'esd/view': { args: OfEsdView; result: EsdViewPanel }
    'esd/view/open': { args: null; result: number }
    'esd/view/close': { args: OfEsdView; result: null }
    'esd/view/activate': { args: OfEsdView; result: null }
    'esd/view/search': { args: SearchInEsdView; result: null }
    'esd/view/select': { args: SelectEsdBlock; result: null }
    'esd/view/go-state': { args: GoToEsdState; result: null }
    'esd/view/go-machine': { args: GoToEsdMachine; result: null }
    'esd/view/back': { args: OfEsdView; result: null }
    'esd/view/unfold': { args: UnfoldEsdFiles; result: null }
    'esd/view/states': { args: ShowEsdStates; result: EsdStates | null }
    'esd/details': { args: OfEsdView; result: EsdDetails | null }
    'esd/value': { args: OfEsdValue; result: EsdValue | null }
    'esd/text': { args: CheckEsdText; result: CheckedEsdText }
    'esd/choices': { args: OfEsdView; result: EsdChoices }
    'esd/catalog': { args: OfEsdView; result: EsdCatalog | null }
    'esd/block/edit': { args: EditOfEsdBlock; result: null }
    'esd/machine/edit': { args: EditOfEsdMachine; result: null }
    'esd/name/suggest': { args: SuggestEsdName; result: SuggestedEsdName }
    'esd/name/check': { args: CheckEsdName; result: CheckedEsdName }
    'esd/file/delete': { args: DeleteEsdFile; result: null }
  }
  interface ProjectTasks {
    'esd/view/open-container': { args: OfEsdView; result: null }
    'esd/name/use': { args: UseEsdName; result: null }
    'esd/container/delete': { args: DeleteEsdContainer; result: null }
  }
}
