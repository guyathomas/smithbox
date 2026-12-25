import type { Component } from 'svelte'
import { expect, test } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import { fakeProps } from '$lib/props/testing'
import type { BhvGraph, BhvHexValue, BhvInfo, BhvSelected } from '../../bindings/ed-havok/bhv_ui'
import Panel from '../hkx/Panel.test.svelte'
import Problems from './tools/Problems.svelte'
import Search from './tools/Search.svelte'
import UsedBy from './tools/UsedBy.svelte'
import Files from './ui/Files.svelte'
import Graph from './ui/Graph.svelte'
import './ui/panels'
import Properties from './ui/Properties.svelte'
import States from './ui/States.svelte'
import Transitions from './ui/Transitions.svelte'

const state: BhvSelected = { object: 21, place: { kind: 'State', state: 1 }, index: 1, count: 2, parent: 5 }
const shown: BhvInfo = {
  hasBinders: true,
  file: {
    doc: 5,
    name: 'w001.bhv',
    binder: 'c0000',
    isUnsaved: false,
    version: 12,
    counts: { states: 2, transitions: 1, conditions: 1, animations: 0 },
  },
  state,
  target: state,
  stateLabel: '[1] ID 7',
  leaving: 1,
}

let project = 1990
async function setup(
  of: Component<Record<string, never>>,
  panel: string,
  info: Partial<BhvInfo> = {},
  more: MockHandlers = {},
) {
  await screen.viewport(900, 750)
  const lists = fakeLists({
    'bhv/files': [
      { id: 1, cells: ['c0000', '', '', 'binder'], open: true },
      { id: 5, cells: ['w001.bhv', 'v12 weapon', 'Two states', 'file'], depth: 1 },
      { id: 6, cells: ['w999.bhv', '', 'It failed to read.', 'unreadable'], depth: 1 },
    ],
    'bhv/states': [
      { id: 20, cells: ['0', '1', '0', '', '1', '0'] },
      { id: 21, cells: ['1', '7', '-1', '[0] TAE 3002', '1', '1'] },
    ],
    'bhv/transitions': [
      { id: 31, cells: ['#0 → [0] ID 1', '', 'transition', '0', '2', '21'], open: true },
      { id: 41, cells: ['#0 type 43', 'SpEffect', 'condition', '0', '1', '31'], depth: 1 },
    ],
    'bhv/incoming': [{ id: 20, cells: ['[0] ID 1  #0'] }],
    'bhv/results': [{ id: 1, cells: ['c0000/w001.bhv', 'Error', '[1] ID 7: leads nowhere', 'Error'] }],
  })
  const mock = mockBackend({
    ...lists.handlers,
    'bhv/info': () => ({ ...shown, ...info }),
    'bhv/status-version': () => 1,
    'bhv/report': () => null,
    'settings/get': () => ({}),
    ...more,
  })
  const id = ++project
  await render(Panel, { of, project: id, panel, editor: 'behavior' })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  return { mock, lists, sent }
}
const radio = (name: string) => screen.getByRole('radio', { name })

test('the files are shown under their binders', async () => {
  const { sent } = await setup(Files, 'bhv/files')
  const row = (hasText: string) => screen.getByRole('treeitem').filter({ hasText })
  await expect.element(row('w001.bhv')).toHaveTextContent('w001.bhv v12 weapon')
  // The file that is shown is made visible
  await expect.poll(() => sent('bhv/files/show')).toHaveLength(1)
  await screen.getByRole('button', { name: 'HAVOK_UI_Options' }).click()
  await screen.getByRole('menuitem', { name: 'BHV_Cog_Collapse_All' }).click()
  await expect.poll(() => sent('bhv/files/open-all')).toEqual([false])
})

test('without files there is a note', async () => {
  const none = { file: null, state: null, target: null, stateLabel: '', leaving: 0 }
  await setup(States, 'bhv/states', none)
  await expect.element(screen.getByText('BHV_Label_Select_File')).toBeVisible()
})

test('a state is added, copied and deleted after a question', async () => {
  const question = { message: 'Delete [1] ID 7?', transitions: 2, slots: 0, shifted: 0, isWarning: true }
  const { sent } = await setup(
    States,
    'bhv/states',
    {},
    { 'bhv/edit': () => null, 'bhv/delete/question': () => question },
  )
  const row = screen.getByRole('option').filter({ hasText: 'TAE 3002' })
  const choose = async (name: RegExp) => {
    await row.click({ button: 'right' })
    await screen.getByRole('menuitem', { name }).click()
  }
  await choose(/^BHV_Edit_Duplicate_State/)
  await expect.poll(() => sent('bhv/edit')).toEqual([{ kind: 'Duplicate', object: 21 }])
  await choose(/^BHV_Edit_Delete_State/)
  await expect.element(screen.getByRole('dialog').getByText(/ID 7/)).toBeVisible()
  await screen.getByRole('button', { name: 'BHV_Delete_Cancel' }).click()
  await choose(/^BHV_Edit_Delete_State/)
  await screen.getByRole('button', { name: 'BHV_Delete_Confirm' }).click()
  await expect.poll(() => sent('bhv/edit').at(-1)).toEqual({ kind: 'Delete', object: 21 })
  expect(sent('bhv/edit')).toHaveLength(2)
  await screen.getByRole('button', { name: 'BHV_Edit_Add_State' }).click()
  await expect.poll(() => sent('bhv/edit').at(-1)).toEqual({ kind: 'AddState', file: 5 })
})

test('transitions and conditions have menus of their own', async () => {
  const { sent } = await setup(Transitions, 'bhv/transitions', {}, { 'bhv/edit': () => null, 'bhv/follow': () => null })
  const row = (hasText: string) => screen.getByRole('treeitem').filter({ hasText })
  await row('type 43').click({ button: 'right' })
  await expect
    .element(screen.getByRole('menuitem', { name: 'BHV_Edit_Run_Later' }))
    .toHaveAttribute('aria-disabled', 'true')
  await screen.getByRole('menuitem', { name: 'BHV_Edit_Add_Condition' }).click()
  await expect.poll(() => sent('bhv/edit')).toEqual([{ kind: 'AddCondition', transition: 31 }])
  await row('→').click({ button: 'right' })
  await screen.getByRole('menuitem', { name: 'BHV_Edit_Try_Sooner' }).click()
  await expect.poll(() => sent('bhv/edit').at(-1)).toEqual({ kind: 'Move', object: 31, by: 1 })
  await row('→').dblClick()
  await expect.poll(() => sent('bhv/follow')).toEqual([31])
})

test('bytes are chosen and changed', async () => {
  const data = {
    object: 21,
    record: 'StateBody',
    bytes: '01000000FF'.padEnd(40, '0'),
    fields: [
      { offset: 0, size: 4, label: 'Animation', type: 's32' },
      { offset: 4, size: 1, label: 'Flag', type: 'u8' },
    ],
  }
  const props = fakeProps({
    21: [{ path: 'StateBody/hex', label: 'Raw', value: [''], widget: { kind: 'Custom', name: 'bhv/hex', data } }],
  })
  const values: BhvHexValue[] = [
    { kind: 'U8', text: '255' },
    { kind: 'Bytes', text: 'FF 00' },
  ]
  const { sent } = await setup(
    Properties,
    'bhv/properties',
    {},
    { ...props.handlers, 'bhv/hex': () => values, 'bhv/hex/set': () => null },
  )
  await expect.element(screen.getByText('BHV_Hex_Click_To_Edit')).toBeVisible()
  await screen.getByRole('button', { name: '0x04: Flag (u8): FF' }).click()
  await expect.poll(() => sent('bhv/hex')).toEqual([{ object: 21, record: 'StateBody', offset: 4 }])
  const field = screen.getByRole('textbox', { name: 'u8' })
  await expect.element(field).toHaveValue('255')
  await field.fill('16')
  await userEvent.keyboard('{Enter}')
  const at = { object: 21, record: 'StateBody', offset: 4 }
  await expect.poll(() => sent('bhv/hex/set')).toEqual([{ at, kind: 'U8', text: '16' }])
  // The arrow keys go through the bytes, and stop at the ends
  await screen.getByRole('button', { name: '0x04: Flag (u8): FF' }).click()
  await screen.getByRole('button', { name: '0x03: Animation (s32): 00' }).click()
  await userEvent.keyboard('{ArrowUp}{ArrowDown}{ArrowDown}{ArrowDown}')
  await expect.poll(() => sent('bhv/hex').at(-1)).toEqual({ ...at, offset: 19 })
})

test('a search shows what it found', async () => {
  let report: unknown = null
  const { sent } = await setup(
    Search,
    'behavior/tools',
    {},
    {
      'bhv/search/fields': () => [
        { key: 'a', label: 'Animation', isFloat: false },
        { key: 'b', label: 'Time', isFloat: true },
      ],
      'bhv/report': () => report as null,
      'bhv/search': () =>
        (report = { run: 4, summary: ['1 matches in 1 files.'] }) as { run: number; summary: string[] },
    },
  )
  await expect.element(screen.getByText('BHV_Tool_Not_Run')).toBeVisible()
  await screen.getByRole('combobox', { name: /^BHV_Column_Field/ }).click()
  await screen.getByRole('option', { name: 'Time' }).click()
  await radio('BHV_Tool_Scope_All').click()
  await screen.getByRole('textbox').fill('0.25')
  await screen.getByRole('button', { name: 'BHV_SearchTool_Find' }).click()
  await expect.poll(() => sent('bhv/search')).toEqual([{ scope: 'All', searchFor: 'Field', field: 'b', text: '0.25' }])
  await expect.element(screen.getByRole('status')).toHaveTextContent('1 matches in 1 files.')
  await screen.getByText('[1] ID 7: leads nowhere').click()
  await expect.poll(() => sent('list/select')).toHaveLength(1)
})

test('without a file only everything can be searched, and no field', async () => {
  const none = { file: null, state: null, target: null, stateLabel: '', leaving: 0 }
  await setup(Search, 'behavior/tools', none, { 'bhv/search/fields': () => [] })
  const find = screen.getByRole('button', { name: 'BHV_SearchTool_Find' })
  await expect.element(screen.getByText('BHV_SearchTool_Field_Needs_File')).toBeVisible()
  await screen.getByRole('combobox', { name: /^BHV_SearchTool_Mode_Header/ }).click()
  await screen.getByRole('option', { name: 'BHV_SearchTool_Mode_StateId' }).click()
  await expect.element(find).toHaveAttribute('aria-disabled', 'true')
  await radio('BHV_Tool_Scope_All').click()
  await expect.element(find).not.toHaveAttribute('aria-disabled', 'true')
})

test('what is selected is looked for', async () => {
  const report = { run: 1, summary: ['None'] }
  const { sent } = await setup(
    UsedBy,
    'behavior/tools',
    {},
    { 'bhv/used-by/selected': () => ({ kind: 'SpEffectParam', id: 2000 }), 'bhv/used-by': () => report },
  )
  await screen.getByRole('button', { name: 'BHV_UsedByTool_From_Selection' }).click()
  const reference = { kind: 'SpEffectParam', id: 2000 }
  await expect.poll(() => sent('bhv/used-by')).toEqual([{ scope: 'All', reference }])
  await expect.element(screen.getByRole('textbox')).toHaveValue('2000')
  await screen.getByRole('textbox').fill('1.5')
  await userEvent.keyboard('{Enter}')
  await expect.element(screen.getByText('PROPS_Invalid_Value')).toBeVisible()
})

test('notes are left out until they are asked for', async () => {
  const report = { run: 1, summary: ['1 files checked'] }
  const { sent } = await setup(
    Problems,
    'behavior/tools',
    {},
    { 'bhv/report': () => report, 'bhv/check': () => report },
  )
  await expect.element(screen.getByText('[1] ID 7: leads nowhere')).toBeVisible()
  await screen.getByRole('checkbox', { name: 'BHV_ProblemsTool_Show_Notes' }).click()
  const args = { tool: 'Problems', run: 1, notes: true }
  await expect.poll(() => sent('list/refresh').at(-1)).toMatchObject({ args })
  await screen.getByRole('button', { name: 'BHV_ProblemsTool_Run' }).click()
  await expect.poll(() => sent('bhv/check')).toEqual([{ scope: 'Binder', withTae: true }])
})

test('the graph lists the transitions of the selected state', async () => {
  const one = (object: number, index: number, target: number) => ({ object, index, target, conditions: 0, tip: 'Tip' })
  const node = (index: number, object: number, column: number, transitions: ReturnType<typeof one>[]) => ({
    object,
    index,
    label: `[${index}]`,
    id: index,
    kind: 0,
    animation: null,
    incoming: 1,
    isInPreamble: false,
    transitions,
    column,
    row: 0,
  })
  const graph: BhvGraph = {
    doc: 5,
    count: 2,
    steps: 0,
    mostStates: 100,
    mostLinks: 300,
    selected: 1,
    states: [node(0, 20, 0, [one(31, 0, 1), one(32, 1, 1)]), node(1, 21, 1, [one(33, 1, 0), one(34, 0, 1)])],
    links: [[0, 1]],
    hiddenStates: 3,
    hiddenLinks: 0,
  }
  const { sent } = await setup(
    Graph,
    'bhv/graph',
    {},
    { 'bhv/graph': ({ steps }) => ({ ...graph, steps: steps ?? 0 }), 'bhv/select': () => null },
  )
  const state = (index: number) => screen.getByRole('option', { name: `[${index}]` })
  await expect.element(state(1)).toHaveAttribute('aria-selected', 'true')
  const pins = () => [...state(1).element().querySelectorAll('.port.kit-cut')].map((pin) => pin.textContent?.trim())
  expect(pins()).toEqual(['BHV_Graph_Pin', 'BHV_Graph_Pin_Self', 'BHV_Graph_Pin_Add'])
  await expect.element(screen.getByText('BHV_Graph_Hidden')).toBeVisible()
  // One link from the other state, and that of the selected one that doesn't lead to itself
  await expect.poll(() => document.querySelectorAll('[data-hit="link"]').length).toBe(2)
  document.querySelector('[data-hit="link"][data-id="p0-1"]')!.dispatchEvent(new MouseEvent('click', { bubbles: true }))
  await expect.poll(() => sent('bhv/select')).toEqual([31])
  await state(0).click()
  await expect.poll(() => sent('bhv/select')).toEqual([31, 20])
  await screen.getByRole('combobox').click()
  await screen.getByRole('option', { name: 'BHV_Graph_Focus_Steps' }).first().click()
  await expect.poll(() => sent('bhv/graph').at(-1)).toEqual({ steps: 1 })
})
