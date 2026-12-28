import { expect, test, vi } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import type { EmevdCatalog } from '../../../bindings/ed-emevd/emevd_core'
import type {
  EmevdArgProperties,
  EmevdLineProperties,
  EmevdScriptView,
  EmevdViewLine,
  EmevdViewPanel,
  EmevdViewRow,
} from '../../../bindings/ed-emevd/ui'
import { blockColor, bytesOf, headOf, isFound, nextMatch, rowAt, rowsOfLines, step, topsOf, wholeOf } from './format'
import Panel from './Panel.test.svelte'
import './panels'
import { newBytes, newValue } from './values'

setTexts({
  EMEVD_Script_Collapsed: '{0} hidden',
  EMEVD_Filter_Matches: '{0} found',
  EMEVD_Edit_Out_Of_Range: '{0} is not in {1} to {2}',
  EMEVD_Event_Id_Taken: '{0} is taken',
})

const none = { text: '', exact: false }
const panel: EmevdViewPanel = {
  version: 1,
  file: { file: 3, name: 'm10', read: true, problem: null },
  event: 10,
  lines: [100],
  active: 100,
  fileSearch: none,
  eventSearch: none,
  scriptSearch: none,
  canGoBack: true,
  copied: 0,
}

const line = (at: number, change: Partial<EmevdViewLine> = {}): EmevdViewLine => ({
  line: 100 + at,
  key: `2003[0${at}]`,
  name: `Do ${at}`,
  hasName: true,
  class: 'Event',
  confidence: 'Shipped',
  kind: 'Command',
  bank: 2003,
  isCap: false,
  layer: null,
  exits: null,
  args: [{ offset: 4, name: 'flag', text: `7${at}`, slot: false, refers: null }],
  raw: '',
  starts: null,
  call: null,
  comment: null,
  ...change,
})
const row = (line: number, change: Partial<EmevdViewRow> = {}): EmevdViewRow => ({
  dimmed: false,
  kind: 'Line',
  line,
  depth: 0,
  endRow: null,
  conditionOf: null,
  isSwitch: false,
  hidden: null,
  ...change,
})

/** A command, a block with one command in it, and a call. */
const script: EmevdScriptView = {
  event: 10,
  id: 5000,
  name: 'Door',
  rest: 'Restart',
  comment: null,
  slots: ['X0_4'],
  undecodedLines: 0,
  badParams: 0,
  brokenJumps: 1,
  lines: [
    line(0),
    line(1, { kind: 'Skip', name: 'Skip It' }),
    line(2, { comment: 'why\nso' }),
    line(3, { kind: 'Call', name: 'Start', starts: { event: 20, label: '6000 Bell', file: null } }),
  ],
  rows: [row(0), row(1, { endRow: 3 }), row(2, { depth: 1 }), row(1, { kind: 'End' }), row(3)],
  brackets: [{ from: 0, to: 3, lane: 0, isGoto: true, broken: true }],
  laneCount: 1,
  matches: null,
}

const arg: EmevdArgProperties = {
  offset: 4,
  name: 'flag',
  japaneseName: null,
  type: 'u8',
  size: 1,
  range: { least: 0, most: 255 },
  value: 1,
  text: '1',
  enum: null,
  enumName: null,
  valueName: null,
  optional: false,
  inferred: false,
  role: 'None',
  roleName: null,
  roleSource: null,
  refers: null,
  warning: null,
  link: null,
  talkLink: null,
  pick: null,
  slot: null,
  slotSource: null,
  newSlot: 'X4_1',
}
const properties: EmevdLineProperties = {
  version: 1,
  line: 100,
  index: 0,
  key: '2003[00]',
  kind: 'Command',
  layer: null,
  layout: {
    name: 'Do 0',
    japaneseName: null,
    class: 'Event',
    confidence: 'Shipped',
    source: null,
    exe: null,
    nameSource: null,
    uses: 7,
    warnings: null,
  },
  problem: null,
  starts: null,
  args: [arg],
  raw: '01000000',
  slots: [{ source: 0, size: 1, name: 'X0_1' }],
}
const catalog: EmevdCatalog = {
  game: 'DS3',
  classes: [
    {
      bank: 1000,
      name: 'Control',
      instructions: [
        {
          id: 3,
          key: '1000[03]',
          name: 'SKIP',
          args: [],
          repeats: false,
          uses: 1,
          confidence: null,
          warnings: null,
          wraps: 'Skip',
        },
      ],
    },
  ],
  enums: [
    {
      key: 'on',
      name: 'On or Off',
      values: [
        { value: 0, name: 'Off' },
        { value: 1, name: 'On' },
      ],
    },
  ],
}

type Which = 'files' | 'events' | 'script' | 'properties'
async function setup(which: Which, change: Partial<EmevdViewPanel> = {}, more: MockHandlers = {}) {
  const lists = fakeLists({
    'emevd/view-files': [
      { id: 3, cells: ['m10', 'Estate', '3 events', '', '*'] },
      { id: 4, cells: ['m20', '', '', 'It is broken', ''] },
    ],
    'emevd/view-events': [
      { id: 10, cells: ['5000', 'Door', '(4)', '', '', 'Door'] },
      { id: 20, cells: ['6000', 'Bell', '(1)', '', 'Bell', ''] },
    ],
  })
  const mock = mockBackend({
    ...lists.handlers,
    'emevd/view': () => ({ ...panel, ...change }),
    'emevd/view/script': () => script,
    'emevd/view/select-line': () => null,
    'emevd/view/select-lines': () => null,
    'emevd/view/collapse': () => null,
    'emevd/view/follow': () => null,
    'emevd/view/search': () => null,
    'emevd/view/back': () => null,
    'emevd/view/read-map': () => null,
    'emevd/catalog': () => catalog,
    'emevd/line': () => properties,
    'emevd/args/set': () => null,
    'emevd/slot/set': () => null,
    'emevd/lines/move': () => null,
    'emevd/selection/can-wrap': () => true,
    'emevd/selection/wrap': () => null,
    'emevd/selection/delete': () => null,
    'emevd/comment/set': () => null,
    'emevd/alias/set': () => null,
    'settings/get': () => ({
      EmevdEditor_Structured_View: true,
      EmevdEditor_Show_Comments: true,
      EmevdEditor_Show_Arg_Names: true,
      EmevdEditor_File_List_Display_Aliases: true,
      EmevdEditor_File_List_Display_Event_Count: true,
      EmevdEditor_Event_List_Display_Aliases: true,
    }),
    'settings/set': () => null,
    ...more,
  })
  const page = await render(Panel, { which })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  return { mock, page, sent, row: (name: string) => page.getByRole('option', { name: new RegExp(name) }) }
}

test('where rows are', () => {
  const tops = topsOf(script.rows)
  expect(tops).toEqual([0, 1.75, 3.5, 5.25, 6, 7.75])
  expect([-1, 0, 1.8, 5.3, 99].map((y) => rowAt(tops, y))).toEqual([0, 0, 1, 3, 4])
  expect(rowAt([0], 5)).toBe(0)
})

test('going from row to row', () => {
  expect(rowsOfLines(script)).toEqual([0, 1, 2, 4])
  expect(step(script, 2, true)).toBe(3)
  expect(step(script, 3, true)).toBeUndefined()
  expect(step(script, 0, false)).toBeNull()
  expect(step(script, null, true)).toBe(0)
  expect(step(script, null, false)).toBeUndefined()
  expect(headOf(script, 2)).toBe(1)
  expect(headOf(script, 3)).toBeUndefined()
  // A collapsed block has no rows for its lines
  const collapsed = { ...script, rows: [row(0), row(1, { hidden: 1 }), row(3)] }
  expect(rowsOfLines(collapsed)).toEqual([0, 1, 1, 2])
  expect(step(collapsed, 1, true)).toBe(3)
  expect(nextMatch([1, 3], 1)).toBe(3)
  expect(nextMatch([1, 3], 3)).toBe(1)
  expect(nextMatch([], null)).toBeUndefined()
})

test('what is typed', () => {
  expect(['0x1F', ' -5 ', '1.5', 'a', ''].map(wholeOf)).toEqual([31, -5, undefined, undefined, undefined])
  expect(bytesOf('0A ff')).toEqual([10, 255])
  expect([bytesOf('0'), bytesOf('zz')]).toEqual([undefined, undefined])
  expect(newValue(arg, '0x10')).toEqual({ Int: 16 })
  expect(() => newValue(arg, '256')).toThrow('256 is not in 0 to 255')
  expect(newValue({ type: 'f32', range: null }, '1.5')).toEqual({ Float: 1.5 })
  expect(() => newValue({ type: 'f32', range: null }, 'x')).toThrow()
  expect(newBytes('0102', 'ff 00')).toEqual({ Bytes: [255, 0] })
  expect(() => newBytes('0102', 'ff')).toThrow()
})

test('the search of the properties, and the colours', () => {
  expect(isFound('fl+u8', 'flag', null, 'u8')).toBe(true)
  expect(isFound('!flag', 'flag')).toBe(false)
  expect(isFound('x | FLAG', 'flag')).toBe(true)
  expect(blockColor({ kind: 'Command', bank: 2000 })).toBe('#388c5c')
  expect(blockColor({ kind: 'Command', bank: 2009 })).toBe('#5961b8')
  expect(blockColor({ kind: 'Call', bank: 2000 })).toBe('#9e428c')
})

test('a file is read once, and then the names of its map', async () => {
  const file = { file: 3, name: 'm10', read: false, problem: null }
  const { sent } = await setup('files', { file }, { 'emevd/view/open-file': () => new Promise(() => {}) })
  await vi.waitFor(() => expect(sent('emevd/view/open-file')).toEqual([{ view: 0 }]))
  expect(sent('emevd/view/read-map')).toEqual([])
  const read = await setup('files')
  await vi.waitFor(() => expect(read.sent('emevd/view/read-map')).toEqual([{ view: 0 }]))
})

test('the name of a file', async () => {
  const { sent, row } = await setup('files')
  await expect.element(row('m10').getByText('Estate')).toBeVisible()
  await row('m10').click({ button: 'right' })
  await screen.getByRole('menuitem', { name: 'EMEVD_Alias_Menu' }).click()
  await screen.getByRole('textbox', { name: 'EMEVD_Alias_Name' }).fill('Mansion')
  await userEvent.keyboard('{Tab}')
  await vi.waitFor(() => expect(sent('emevd/alias/set')).toEqual([{ item: 3, text: 'Mansion' }]))
})

test('a new event at a free ID', async () => {
  const check = (args: unknown) => ((args as { id: number }).id === 6000 ? 'It is taken' : null)
  const { sent, page } = await setup(
    'events',
    {},
    { 'emevd/event/suggest-id': () => ({ id: 5001 }), 'emevd/event/check-id': check, 'emevd/event/add': () => null },
  )
  await page.getByRole('button', { name: 'EMEVD_Event_New' }).click()
  const dialog = screen.getByRole('dialog')
  const id = dialog.getByRole('textbox', { name: 'EMEVD_Event_Id_Header' })
  await expect.element(id).toHaveValue('5001')
  const create = dialog.getByRole('button', { name: 'EMEVD_Event_Create' })
  await id.fill('6000')
  await expect.element(dialog.getByText('It is taken')).toBeVisible()
  await expect.element(create).toBeDisabled()
  await id.fill('5002')
  await expect.element(create).toBeEnabled()
  await create.click()
  const added = { view: 0, file: 3, after: 10, id: 5002, rest: 'Default' }
  await vi.waitFor(() => expect(sent('emevd/event/add')).toEqual([added]))
})

test('blocks are selected, collapsed and followed', async () => {
  const { sent, page, row } = await setup('script')
  await expect.element(row('Do 0')).toHaveAttribute('aria-selected', 'true')
  await row('Skip It')
    .getByText('Skip It')
    .click({ modifiers: ['Shift'] })
  await vi.waitFor(() => expect(sent('emevd/view/select-line')).toEqual([{ view: 0, line: 101, how: 'Range' }]))
  ;(page.container.querySelector('[data-toggle]') as HTMLElement).dispatchEvent(
    new PointerEvent('pointerdown', { bubbles: true, isPrimary: true }),
  )
  await vi.waitFor(() => expect(sent('emevd/view/collapse')).toEqual([{ view: 0, line: 101, collapsed: true }]))
  await row('Start').getByText('Start').dblClick()
  await vi.waitFor(() => expect(sent('emevd/view/follow')).toEqual([{ view: 0, line: 103 }]))
})

test('blocks by the keyboard', async () => {
  const { sent, page } = await setup('script')
  const list = page.getByRole('listbox')
  await expect.element(page.getByText('Skip It')).toBeVisible()
  ;(list.element() as HTMLElement).focus()
  await userEvent.keyboard(
    '{ArrowDown}{ArrowUp}{Shift>}{ArrowDown}{/Shift}{Backspace}{ControlOrMeta>}a{/ControlOrMeta}',
  )
  await vi.waitFor(() =>
    expect(sent('emevd/view/select-line')).toEqual([
      { view: 0, line: 101, how: 'One' },
      { view: 0, line: null, how: 'One' },
      { view: 0, line: 101, how: 'Range' },
    ]),
  )
  expect(sent('emevd/view/back')).toEqual([{ view: 0 }])
  expect(sent('emevd/view/select-lines')).toEqual([{ view: 0, lines: [100, 101, 102, 103] }])
})

test('the next block that the search finds', async () => {
  const { sent, page } = await setup(
    'script',
    { scriptSearch: { text: 'x', exact: false } },
    { 'emevd/view/script': () => ({ ...script, matches: [0, 2] }) },
  )
  await expect.element(page.getByText('2 found')).toBeVisible()
  await page.getByRole('button', { name: 'EMEVD_Filter_Go_To' }).click()
  await vi.waitFor(() => expect(sent('emevd/view/select-line')).toEqual([{ view: 0, line: 102, how: 'One' }]))
})

test('a click on a value opens its fields', async () => {
  const { sent, row } = await setup('script')
  await row('Do 0').getByText('70').click()
  const field = screen.getByRole('dialog').getByRole('textbox', { name: 'flag' })
  await field.fill('300')
  await userEvent.keyboard('{Enter}')
  await expect.element(screen.getByText('300 is not in 0 to 255')).toBeVisible()
  expect(sent('emevd/args/set')).toEqual([])
  await field.fill('0x20')
  await userEvent.keyboard('{Enter}')
  const change = { line: 100, offset: 4, value: { Int: 32 } }
  await vi.waitFor(() => expect(sent('emevd/args/set')).toEqual([{ view: 0, changes: [change] }]))
})

test('a comment beside a block', async () => {
  const { sent, page } = await setup('script')
  await page.getByRole('button', { name: 'why…' }).click()
  const field = page.getByRole('textbox', { name: 'EMEVD_Comment_Edit' })
  await expect.element(field).toHaveFocus()
  await field.fill('because')
  await userEvent.click(page.getByRole('textbox', { name: 'EMEVD_Script_Header' }))
  await vi.waitFor(() => expect(sent('emevd/comment/set')).toEqual([{ item: 102, text: 'because' }]))
})

test('the menu of a block', async () => {
  const { sent, row } = await setup('script')
  await row('Do 0').getByText('Do 0').click({ button: 'right' })
  await screen.getByRole('menuitem', { name: 'EMEVD_Edit_Op_Wrap_Menu' }).click()
  await screen.getByRole('menuitem', { name: 'EMEVD_Edit_Op_Wrap_Skip' }).click()
  await screen.getByRole('menuitem', { name: /^SKIP/ }).click()
  await vi.waitFor(() => expect(sent('emevd/selection/wrap')).toEqual([{ view: 0, bank: 1000, id: 3 }]))
})

test('a block is dragged to another place', async () => {
  const { sent, row } = await setup('script')
  const from = row('Start').getByText('Start').element().getBoundingClientRect()
  const to = row('Do 2').getByText('Do 2').element().getBoundingClientRect()
  const fire = (type: string, { x, y }: DOMRect, buttons: number) =>
    (document.elementFromPoint(x + 3, y + 5) ?? document.body).dispatchEvent(
      new PointerEvent(type, { bubbles: true, isPrimary: true, clientX: x + 3, clientY: y + 5, buttons, pointerId: 1 }),
    )
  // Capturing needs a pointer that is there
  Element.prototype.setPointerCapture = () => {}
  fire('pointerdown', from, 1)
  fire('pointermove', to, 1)
  fire('pointerup', to, 0)
  const moved = { view: 0, lines: [103], place: { Row: { kind: 'Line', line: 102 } } }
  await vi.waitFor(() => expect(sent('emevd/lines/move')).toEqual([moved]))
})

test('an argument with names for its values, or with a parameter', async () => {
  const named = { ...arg, enum: 'on', enumName: 'On or Off', valueName: 'On' }
  const { sent, page } = await setup('properties', {}, { 'emevd/line': () => ({ ...properties, args: [named] }) })
  await page.getByRole('combobox', { name: /On or Off/ }).click()
  await screen.getByRole('option', { name: '0: Off' }).click()
  const change = { line: 100, offset: 4, value: { Int: 0 } }
  await vi.waitFor(() => expect(sent('emevd/args/set')).toEqual([{ view: 0, changes: [change] }]))
  await page.getByRole('combobox', { name: /EMEVD_Edit_Slot/ }).click()
  await screen.getByRole('option', { name: 'X0_1' }).click()
  await vi.waitFor(() => expect(sent('emevd/slot/set')).toEqual([{ view: 0, line: 100, offset: 4, slot: { At: 0 } }]))
})

test('a flag that the game ignores has a mark', async () => {
  const flag = { ...arg, role: 'EventFlag' as const, refers: 'Event flag: Map m11', warning: 'Not stored\nBecause' }
  const line = (args: EmevdArgProperties[]) => ({ 'emevd/line': () => ({ ...properties, args }) })
  const { page } = await setup('properties', {}, line([flag, { ...flag, offset: 8, warning: null }]))
  await expect.element(page.getByText('Event flag: Map m11').first()).toBeVisible()
  await expect.element(page.getByRole('img', { name: /Not stored/ })).toBeVisible()
  expect(page.getByRole('img', { name: /Not stored/ }).elements()).toHaveLength(1)
})

test('the bytes of a line without a layout', async () => {
  const raw = { ...properties, layout: null, args: [], raw: '0102' }
  const { sent, page } = await setup('properties', {}, { 'emevd/line': () => raw })
  await page.getByRole('textbox', { name: 'EMEVD_Properties_Raw' }).fill('0a 0b')
  await userEvent.keyboard('{Enter}')
  const change = { line: 100, offset: 0, value: { Bytes: [10, 11] } }
  await vi.waitFor(() => expect(sent('emevd/args/set')).toEqual([{ view: 0, changes: [change] }]))
})
