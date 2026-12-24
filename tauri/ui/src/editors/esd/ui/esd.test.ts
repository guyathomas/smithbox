import { expect, test, vi } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import type { EsdCommandDetails, EsdConditionDetails, EsdDetails, EsdValue } from '../../../bindings/ed-esd/ui'
import { condition, handlers, panel, rows, states } from '../testing'
import { blockColor, isMatch, isSame, lineOf, nextMatch, rowAt, shortened, step, topsOf } from './format'
import Panel from './Panel.test.svelte'
import './panels'

setTexts({
  ESD_Filter_Matches: '{0} found',
  ESD_States_State_Title: 'State {0}',
  ESD_MachineList_Info_Called: '{0} states, {1} calls',
  ESD_MachineList_Info: '{0} states',
  ESD_Properties_Add_Named_Arg: 'Add {0}',
  ESD_Properties_Shared: 'In {0} places',
  ESD_Text_Compiles: '{0} bytes',
  ESD_Text_At: 'at {0}',
})

const command = { block: 11, state: '0' }
const transition = { block: 12, state: '0' }
const value: EsdValue = {
  path: [0, 0],
  label: 'GetFlag › flag',
  what: 'flag (int)',
  comment: null,
  look: 'Int',
  text: '70',
  options: [],
  role: 'Event flag',
  warning: null,
  links: [],
}
const ofTest: EsdConditionDetails = {
  block: transition,
  shared: 1,
  target: '5',
  test: { text: 'GetFlag(70) == 1', values: [value], bytes: '4F 86', code: [{ depth: 0, op: '4F', text: '15' }] },
  pass: [],
  subconditions: [],
  isFirst: true,
  isLast: true,
  canHoldConditions: true,
  canHoldCommands: true,
}
const single: EsdValue = { ...value, path: [], label: 'flag', text: '71' }
const ofCommand: EsdCommandDetails = {
  block: command,
  what: { kind: 'Game' },
  name: 'SetFlag',
  bank: 1,
  id: 11,
  comment: null,
  countWarning: 'There should be two',
  args: [
    {
      name: 'flag',
      what: 'int',
      comment: null,
      isOptional: false,
      canRemove: true,
      value: single,
      expression: { text: '71', values: [], bytes: '82', code: [] },
    },
  ],
  nextArg: 'state',
  isFirst: true,
  isLast: true,
}

type Which = 'files' | 'machines' | 'states' | 'properties'
async function setup(which: Which, more: MockHandlers = {}) {
  const lists = fakeLists({
    'esd/view-files': [
      { id: 1, cells: ['Talk', '', '', '', '', '', ''], heading: true, open: true },
      { id: 2, cells: ['m30', '', '1', '', '', '', ''], depth: 1, open: true },
      { id: 3, cells: ['t300000', '', '2', '', '*', '', ''], depth: 2 },
    ],
    'esd/view-machines': [
      { id: 1, cells: ['1', 'Talk', '4', '', '', '', '1', '0x1', '0'] },
      { id: 0x7fffffff, cells: ['x0', '', '1', '', '', 'It is used', '2147483647', '0x7FFFFFFF', '2'] },
    ],
  })
  const mock = mockBackend({ ...lists.handlers, ...handlers, ...more })
  const page = await render(Panel, { which })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  return { mock, page, sent, row: (name: string) => page.getByRole('option', { name: new RegExp(name) }) }
}

test('where the rows are, and going from one to the next', () => {
  const tops = topsOf(rows)
  expect(tops.map((top) => Math.round(top * 100) / 100)).toEqual([0, 2.1, 3.5, 5.25, 7, 8.75, 9.5])
  expect([-1, 0, 2.2, 9, 99].map((y) => rowAt(tops, y))).toEqual([0, 0, 1, 5, 5])
  // Not to headings and feet
  expect([step(rows, 0, true), step(rows, 2, false), step(rows, 4, true), step(rows, -1, true)]).toEqual([
    2,
    0,
    undefined,
    0,
  ])
  expect([nextMatch([1, 3], 1), nextMatch([1, 3], 3), nextMatch([], 0)]).toEqual([3, 1, undefined])
  expect(isSame(command, { ...command, state: '1' })).toBe(false)
})

test('blocks as text, and their colours', () => {
  expect(lineOf(condition.test!)).toBe('GetFlag(70) == 1')
  expect(shortened('GetFlag(70)', 8)).toBe('GetFlag…')
  expect(rows.map(blockColor).slice(0, 5)).toEqual(['#9e4d2e', '#5c5c66', '#388c5c', '#336bb3', '#9e428c'])
  expect(isMatch('flag+!get | 11', false, ['SetFlag', '1:12'])).toBe(true)
  expect(isMatch('flag', true, ['SetFlag'])).toBe(false)
})

test('the name of a copied file', async () => {
  const suggested = { name: 't300200', first: null, source: 't300000', binder: 'm30', isTalk: true }
  const { page, sent } = await setup('files', {
    'esd/name/suggest': () => suggested,
    'esd/name/check': (args) => ({
      refusal: (args as { name: string }).name === 'x' ? 'It is no name' : null,
      firstRefusal: null,
      warning: null,
    }),
    'esd/name/use': () => null,
  })
  await expect.element(page.getByText('t300000*')).toBeVisible()
  await page.getByText('t300000*').click({ button: 'right' })
  await screen.getByRole('menuitem', { name: 'ESD_File_Duplicate', exact: true }).click()
  const dialog = screen.getByRole('dialog')
  const name = dialog.getByRole('textbox')
  await expect.element(name).toHaveValue('t300200')
  await name.fill('x')
  await expect.element(dialog.getByText('It is no name')).toBeVisible()
  const apply = dialog.getByRole('button', { name: 'ESD_File_Duplicate_Button' })
  await expect.element(apply).toBeDisabled()
  await name.fill('t300300')
  await expect.element(apply).toBeEnabled()
  await apply.click()
  const used = { view: 0, of: { kind: 'DuplicateFile', file: 3 }, name: 't300300', first: null }
  await vi.waitFor(() => expect(sent('esd/name/use')).toEqual([used]))
})

test('machines, and why one can not be deleted', async () => {
  const { sent, row } = await setup('machines')
  await expect.element(row('x0').getByText('1 states, 2 calls')).toBeVisible()
  await expect.element(row('Talk|4 states').first().getByText('4 states')).toBeVisible()
  await row('x0').click({ button: 'right' })
  await expect
    .element(screen.getByRole('menuitem', { name: 'ESD_Edit_Delete_Machine' }))
    .toHaveAttribute('aria-disabled', 'true')
  await screen.getByRole('menuitem', { name: 'ESD_Edit_Duplicate_Machine' }).click()
  const edit = { kind: 'Duplicate', machine: '2147483647' }
  await vi.waitFor(() => expect(sent('esd/machine/edit')).toEqual([{ view: 0, edit }]))
})

test('blocks are selected and followed', async () => {
  const { page, sent, row } = await setup('states')
  await expect.element(row('Wait')).toHaveAttribute('aria-selected', 'true')
  await row('SetFlag').getByText('SetFlag').click()
  await vi.waitFor(() => expect(sent('esd/view/select')).toEqual([{ view: 0, block: command }]))
  await row('Run x0').getByText('Run x0').dblClick()
  await vi.waitFor(() => expect(sent('esd/view/go-machine')).toEqual([{ view: 0, machine: '2147483647' }]))
  await page.getByRole('button', { name: 'ESD_States_Back' }).click()
  await vi.waitFor(() => expect(sent('esd/view/back')).toEqual([{ view: 0 }]))
})

test('blocks by the keyboard', async () => {
  const { page, sent } = await setup('states', { 'esd/view': () => ({ ...panel, block: transition }) })
  await expect.element(page.getByText('Wait')).toBeVisible()
  ;(page.getByRole('listbox').element() as HTMLElement).focus()
  await userEvent.keyboard('{ArrowUp}{ArrowDown}{Enter}')
  await vi.waitFor(() => expect(sent('esd/view/go-state')).toEqual([{ view: 0, state: '5' }]))
  expect(sent('esd/view/select')).toEqual([
    { view: 0, block: command },
    { view: 0, block: { block: 13, state: '0' } },
  ])
})

test('the next block that the search finds', async () => {
  const { page, sent } = await setup('states', { 'esd/view/states': () => ({ ...states, matches: [0, 2] }) })
  await expect.element(page.getByText('2 found')).toBeVisible()
  await page.getByRole('button', { name: 'ESD_Filter_Go_To' }).click()
  await vi.waitFor(() => expect(sent('esd/view/select')).toEqual([{ view: 0, block: command }]))
})

test('a click on a value opens its field', async () => {
  const { sent, row } = await setup('states', { 'esd/value': () => value })
  await row('GetFlag').getByText('70').click()
  const field = screen.getByRole('dialog').getByRole('textbox')
  await field.fill('80')
  await userEvent.keyboard('{Enter}')
  expect(sent('esd/value')).toEqual([{ of: { view: 0, block: transition, arg: null }, path: [0, 0] }])
  const edit = { kind: 'SetValue', arg: null, path: [0, 0], text: '80' }
  await vi.waitFor(() => expect(sent('esd/block/edit')).toEqual([{ view: 0, block: transition, edit }]))
})

test('another target for a transition', async () => {
  const { page, sent } = await setup('states')
  await expect.element(page.getByText('Wait')).toBeVisible()
  await userEvent.click(page.container.querySelector('[data-target]')!)
  const box = screen.getByRole('dialog')
  await expect.element(box.getByRole('option', { name: '5' })).toHaveAttribute('aria-selected', 'true')
  await box.getByRole('option', { name: '0 Wait' }).click()
  const edit = { kind: 'SetTarget', state: '0' }
  await vi.waitFor(() => expect(sent('esd/block/edit')).toEqual([{ view: 0, block: transition, edit }]))
})

test('a test is written as text', async () => {
  const { page, sent } = await setup('states', {
    'esd/view': () => ({ ...panel, block: transition }),
    'esd/text': (args) => {
      const { text } = args as { text: string | null }
      const isWrong = text === '('
      return {
        text: text ?? 'GetFlag(70) == 1',
        size: isWrong ? null : 7,
        isSame: text === null,
        problem: isWrong ? 'Nothing is in it' : null,
        position: 0,
      }
    },
  })
  await expect.element(page.getByText('Wait')).toBeVisible()
  ;(page.getByRole('listbox').element() as HTMLElement).focus()
  await userEvent.keyboard('{F2}')
  const field = screen.getByRole('dialog').getByRole('textbox')
  await expect.element(field).toHaveValue('GetFlag(70) == 1')
  await field.fill('(')
  await expect.element(screen.getByText(/Nothing is in it/)).toBeVisible()
  await userEvent.keyboard('{Enter}')
  await field.fill('getf')
  await screen.getByRole('button', { name: 'GetFlag' }).click()
  await expect.element(field).toHaveValue('GetFlag(')
  await field.fill('1')
  await expect.element(screen.getByText('7 bytes')).toBeVisible()
  await userEvent.keyboard('{Enter}')
  const edit = { kind: 'SetText', arg: null, text: '1' }
  await vi.waitFor(() => expect(sent('esd/block/edit')).toEqual([{ view: 0, block: transition, edit }]))
})

test('the menu of a block, and a command that is added', async () => {
  const { sent, row } = await setup('states')
  await row('SetFlag').getByText('SetFlag').click({ button: 'right' })
  await screen.getByRole('menuitem', { name: 'ESD_Edit_Insert_After' }).click()
  const filter = screen.getByRole('dialog').getByRole('textbox')
  await expect.element(filter).toHaveFocus()
  await filter.fill('shop')
  await userEvent.keyboard('{Enter}')
  const edit = { kind: 'AddCommand', command: { kind: 'Known', bank: 1, id: 12 }, place: 'Behind' }
  await vi.waitFor(() => expect(sent('esd/block/edit')).toEqual([{ view: 0, block: command, edit }]))
})

test('a comment beside a block', async () => {
  const { page, sent } = await setup('states')
  await page.getByRole('button', { name: 'why…' }).click()
  const field = page.getByRole('textbox', { name: 'ESD_Comment_Edit' })
  await expect.element(field).toHaveFocus()
  await field.fill('because')
  await userEvent.click(page.getByRole('textbox', { name: 'ESD_States_Header' }))
  await vi.waitFor(() => expect(sent('esd/comment/set')).toEqual([{ block: 11, text: 'because' }]))
})

test('a command is dragged to another place', async () => {
  const { sent, row } = await setup('states')
  await userEvent.dragAndDrop(row('SetFlag').getByText('SetFlag'), row('Run x0').getByText('Run x0'))
  const moved = { view: 0, block: command, edit: { kind: 'MoveTo', to: { block: 13, state: '0' } } }
  await vi.waitFor(() => expect(sent('esd/block/edit')).toEqual([moved]))
})

test('the properties of a transition', async () => {
  const { page, sent } = await setup('properties', {
    'esd/details': () => ({ kind: 'Condition', version: 1, ...ofTest, shared: 3 }),
    'settings/get': () => ({ EsdEditor_Properties_Display_Bytecode: true }),
  })
  await expect.element(page.getByText('In 3 places')).toBeVisible()
  await expect.element(page.getByText('4F 86')).toBeVisible()
  await page.getByRole('textbox', { name: 'GetFlag › flag' }).fill('0x50')
  await userEvent.keyboard('{Enter}')
  await page.getByRole('button', { name: 'ESD_Properties_Always' }).click()
  await vi.waitFor(() =>
    expect(sent('esd/block/edit')).toEqual([
      { view: 0, block: transition, edit: { kind: 'SetValue', arg: null, path: [0, 0], text: '0x50' } },
      { view: 0, block: transition, edit: { kind: 'SetAlways' } },
    ]),
  )
})

test('the properties of a command', async () => {
  const { page, sent } = await setup('properties', {
    'esd/details': () => ({ kind: 'Command', version: 1, ...ofCommand }),
  })
  await expect.element(page.getByText('There should be two')).toBeVisible()
  await page.getByRole('button', { name: 'Add state' }).click()
  // The value as an expression
  await page.getByRole('button', { name: 'ESD_Properties_As_Expression_TT' }).click()
  await page.getByRole('textbox', { name: 'flag' }).fill('GetFlag(1)')
  await userEvent.keyboard('{Enter}')
  await vi.waitFor(() =>
    expect(sent('esd/block/edit')).toEqual([
      { view: 0, block: command, edit: { kind: 'AddArgument' } },
      { view: 0, block: command, edit: { kind: 'SetText', arg: 0, text: 'GetFlag(1)' } },
    ]),
  )
})

test('the properties of a machine and a state', async () => {
  const machine: EsdDetails = {
    kind: 'Machine',
    version: 1,
    file: 't300000',
    script: 'Talk',
    format: 'V3',
    isDes: false,
    problems: [],
    problemCount: 0,
    name: null,
    machine: 'x0',
    isSub: true,
    stateCount: 4,
    callers: [{ machine: '1', title: '1 Talk', calls: 2 }],
    catalog: null,
    catalogSource: null,
  }
  const first = await setup('properties', { 'esd/details': () => machine })
  await first.page.getByRole('button', { name: '1 Talk (2)' }).click()
  await vi.waitFor(() => expect(first.sent('esd/view/go-machine')).toEqual([{ view: 0, machine: '1' }]))
  await first.page.unmount()
  const state: EsdDetails = {
    kind: 'State',
    version: 1,
    block: { block: 10, state: '0' },
    name: 'Wait',
    entry: 1,
    during: 0,
    exit: 0,
    conditions: 1,
    reachedFrom: ['5'],
    deleteRefusal: null,
    branchRefusal: null,
    removeRefusal: null,
  }
  const second = await setup('properties', { 'esd/details': () => state })
  await second.page.getByRole('button', { name: 'State 5' }).click()
  await vi.waitFor(() => expect(second.sent('esd/view/go-state')).toEqual([{ view: 0, state: '5' }]))
})
