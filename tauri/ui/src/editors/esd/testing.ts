/** A machine for the tests of the page and the tools, with what the backend says of it. */
import type { MockHandlers } from '$lib/api/mock'
import type { EsdBlockRow, EsdCatalog, EsdChip, EsdStates, EsdViewPanel } from '../../bindings/ed-esd/ui'

const none = { text: '', exact: false }
export const panel: EsdViewPanel = {
  version: 1,
  container: {
    container: 2,
    name: 'm30',
    isBinder: true,
    read: true,
    problem: null,
    alias: '',
    deleteRefusal: null,
    deleteTip: '',
  },
  file: { file: 3, name: 't300000', problem: null, alias: '', deleteRefusal: null },
  machine: '1',
  block: { block: 10, state: '0' },
  fileSearch: none,
  machineSearch: none,
  stateSearch: none,
  canGoBack: true,
  isDes: false,
}

const chip = (text: string, change: Partial<EsdChip> = {}): EsdChip => ({
  look: 'Literal',
  text,
  name: null,
  tip: null,
  path: [],
  inside: [],
  ...change,
})
const base = {
  depth: 0,
  state: null,
  block: null,
  tip: '',
  comment: null,
  hasProblem: false,
  dimmed: false,
}
export const condition: Extract<EsdBlockRow, { kind: 'Condition' }> = {
  ...base,
  kind: 'Condition',
  state: '0',
  block: 12,
  depth: 1,
  test: chip('==', {
    look: 'Operator',
    inside: [
      chip('GetFlag', { look: 'Function', path: [0], inside: [chip('70', { path: [0, 0] })] }),
      chip('1', { path: [1] }),
    ],
  }),
  isAlways: false,
  target: '5',
  isMissing: false,
  hasSubconditions: false,
  shared: 1,
  endRow: 5,
  isCut: false,
  branch: null,
}

/** The state 0 with a command and a transition that holds another command, and a call. */
export const rows: EsdBlockRow[] = [
  { ...base, kind: 'State', state: '0', block: 10, name: 'Wait', isStart: true, isUnreached: false, step: null },
  { ...base, kind: 'Section', depth: 1, list: 'Entry' },
  {
    ...base,
    kind: 'Command',
    depth: 2,
    state: '0',
    block: 11,
    comment: 'why\nso',
    name: 'SetFlag',
    style: 'Known',
    callee: null,
    isMissing: false,
    args: [chip('71', { name: 'Door' })],
  },
  condition,
  {
    ...base,
    kind: 'Command',
    depth: 2,
    state: '0',
    block: 13,
    name: 'Run x0',
    style: 'Call',
    callee: '2147483647',
    isMissing: false,
    args: [],
  },
  { ...base, kind: 'ConditionEnd', depth: 1, startRow: 3 },
]

export const states: EsdStates = {
  version: 1,
  machine: '1',
  title: '1 Talk',
  stateCount: 1,
  called: 0,
  unreached: 0,
  rawJumps: 0,
  hasCatalog: true,
  problemCount: 0,
  problems: [],
  rows,
  matches: null,
}

export const catalog: EsdCatalog = {
  commands: [
    { bank: 1, id: 11, name: 'SetFlag', tip: 'Sets a flag', seen: true },
    { bank: 1, id: 12, name: 'OpenShop', tip: 'Opens a shop', seen: false },
  ],
  functions: [{ bank: 0, id: 15, name: 'GetFlag', tip: 'Reads a flag', seen: true }],
}

export const handlers: MockHandlers = {
  'esd/view': () => panel,
  'esd/view/states': () => states,
  'esd/view/select': () => null,
  'esd/view/go-state': () => null,
  'esd/view/go-machine': () => null,
  'esd/view/back': () => null,
  'esd/view/search': () => null,
  'esd/details': () => null,
  'esd/catalog': () => catalog,
  'esd/choices': () => ({
    version: 1,
    states: [
      { id: '0', label: '0 Wait' },
      { id: '5', label: '5' },
    ],
    machines: [{ id: '2147483647', label: 'x0' }],
    args: 1,
  }),
  'esd/block/edit': () => null,
  'esd/machine/edit': () => null,
  'esd/comment/set': () => null,
  'esd/search/asked': () => null,
  'settings/get': () => ({
    EsdEditor_Code_View: false,
    EsdEditor_Show_Comments: true,
    EsdEditor_File_List_Display_Counts: true,
    EsdEditor_Machine_List_Display_State_Count: true,
    EsdEditor_Machine_List_Display_Call_Count: true,
  }),
  'settings/set': () => null,
}
