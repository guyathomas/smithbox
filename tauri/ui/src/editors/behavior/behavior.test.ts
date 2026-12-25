import type { Component } from 'svelte'
import { expect, test } from 'vitest'
import { page as screen } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import type { BehaviorSelected, BehaviorViewInfo } from '../../bindings/ed-havok/behavior_ui'
import type { HavokViewInfo } from '../../bindings/ed-havok/editor_ui'
import Panel from '../hkx/Panel.test.svelte'
import Categories from './ui/Categories.svelte'
import Contents from './ui/Contents.svelte'

setTexts({
  HAVOK_EventView_Open_Shared: 'Open {0}',
  HAVOK_OutlineView_Shared: 'shared x{0}',
  HAVOK_Modifiers_All_Types: 'All types ({0})',
})

const nothing = () => null
const file: HavokViewInfo = {
  category: 'Behavior',
  binder: { path: '/chr/c2010.behbnd.dcx', row: 1, name: 'c2010', doc: 5, isLoose: false },
  file: { file: 21, row: 21, name: 'c9997', path: 'Behaviors/c9997.hkx', doc: 6, isBehavior: true },
  picked: [21],
  compressed: 0,
  hidden: 0,
  error: null,
  asked: null,
  canPaste: false,
  jumps: 0,
  needsStatuses: false,
  compressions: [],
  index: null,
}
const behavior: BehaviorViewInfo = {
  doc: 6,
  contents: 'Outline',
  hasSelectors: true,
  active: null,
  jumps: 0,
  canGoBack: false,
  canGoForward: false,
  events: 2,
  hasDuplicateEvents: false,
  shared: null,
  modifiers: [
    { name: 'hkbModifierList', count: 1 },
    { name: 'hkbTwistModifier', count: 2 },
  ],
  animations: { character: 'c2010', unread: null, timeActs: 3, files: 4, error: null },
  hasBasePoses: false,
  uncompared: null,
}
const clicked: BehaviorSelected = {
  contents: 'Events',
  object: null,
  label: '1: W_Idle',
  path: [],
  before: 0,
  heldBy: null,
  uses: 0,
  names: ['W_Idle', 'W_Move'],
}

let project = 2900
async function setup(
  of: Component<Record<string, never>>,
  info: Partial<BehaviorViewInfo> | null = {},
  more: MockHandlers = {},
) {
  await screen.viewport(900, 750)
  const lists = fakeLists({
    'behavior/outline': [
      { id: 1, cells: ['Root_SM', 'SM', '', '', '', '', '11'], open: true },
      { id: 2, cells: ['Shared', 'CMSG', '3', '', '', '', '12'], depth: 1 },
    ],
    'behavior/objects': [{ id: 31, cells: ['Twist', 'hkbTwistModifier', '', '1'] }],
    'behavior/names': [
      { id: 41, cells: ['1', 'W_Idle', 'x2 uses', ''] },
      { id: 42, cells: ['3', 'W_Move', '→ Root › Move', ''] },
    ],
    'havok/outline': [{ id: 51, cells: ['hkRootLevelContainer', '', ''] }],
  })
  const state = { info: info && { ...behavior, ...info } }
  // The texts are looked for by the tests, not by the list
  const plain = (name: 'list/open' | 'list/refresh') => (args: never) =>
    (lists.handlers[name] as (args: unknown) => unknown)({
      ...(args as object),
      args: { ...(args as { args: object }).args, filter: '' },
    })
  const mock = mockBackend({
    ...lists.handlers,
    'list/open': plain('list/open') as never,
    'list/refresh': plain('list/refresh') as never,
    'behavior/view/info': () => state.info,
    'behavior/view/selected': () => clicked,
    'behavior/changes/load': nothing,
    'havok/view/info': () => file,
    'havok/properties/load': nothing,
    'settings/get': () => ({}),
    ...more,
  })
  const id = ++project
  await render(Panel, { of, project: id, panel: 'behavior/contents' })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  const changed = (more: Partial<BehaviorViewInfo>) => {
    state.info = { ...behavior, ...state.info, ...more }
    mock.emit({ kind: 'view-changed', project: id, editor: 'behavior', view: 0, change: 'Active' })
  }
  return { mock, sent, changed }
}
const args = (sent: unknown[]) => (sent.at(-1) as { args: unknown } | undefined)?.args

test('a category is chosen, and the animations need selectors', async () => {
  const { sent, changed } = await setup(Categories, {}, { 'behavior/contents': nothing })
  await screen.getByText('HAVOK_BehaviorView_Tab_Events').click()
  expect(sent('behavior/contents')).toEqual([{ view: 0, contents: 'Events' }])
  await expect.element(screen.getByText('HAVOK_BehaviorView_Tab_Animations')).toBeVisible()
  changed({ hasSelectors: false })
  await expect.element(screen.getByText('HAVOK_BehaviorView_Tab_Animations')).not.toBeInTheDocument()
})

test('a file that is no behavior has the tree of all objects', async () => {
  await setup(Contents, null)
  await expect.element(screen.getByText('hkRootLevelContainer')).toBeVisible()
})

test('the outline goes back and forward', async () => {
  const { sent, changed } = await setup(Contents, {}, { 'behavior/history': nothing })
  await expect.element(screen.getByText('shared x3')).toBeVisible()
  const back = screen.getByRole('button', { name: 'HAVOK_Cog_Back' })
  await expect.element(back).toHaveAttribute('aria-disabled', 'true')
  changed({ canGoBack: true })
  await expect.element(back).not.toHaveAttribute('aria-disabled')
  await back.click()
  expect(sent('behavior/history')).toEqual([{ view: 0, isForward: false }])
})

test('a jump ends the search, which the lists share', async () => {
  const { sent, changed } = await setup(Contents)
  const search = screen.getByRole('textbox')
  await search.fill('Root')
  await expect.poll(() => args(sent('list/refresh'))).toMatchObject({ text: 'Root' })
  changed({ contents: 'Events' })
  await expect.element(screen.getByText('1: W_Idle')).toBeVisible()
  await expect.element(search).toHaveValue('Root')
  changed({ jumps: 1 })
  await expect.element(search).toHaveValue('')
  await expect.poll(() => args(sent('list/refresh'))).toMatchObject({ contents: 'Events', text: '' })
})

test('events are filtered, and the names of all selected ones copied', async () => {
  const { sent } = await setup(Contents, { contents: 'Events', active: 41 }, { 'platform/write-clipboard': nothing })
  await screen.getByRole('combobox').click()
  expect(screen.getByText('HAVOK_EventView_Filter_Duplicates').elements()).toHaveLength(0)
  await screen.getByRole('option', { name: 'HAVOK_EventView_Filter_Unused' }).click()
  await expect.poll(() => args(sent('list/refresh'))).toMatchObject({ events: 'Unused' })
  await screen.getByRole('button', { name: 'HAVOK_EventView_Copy_Name' }).click()
  await expect.poll(() => sent('platform/write-clipboard')).toEqual(['W_Idle\nW_Move'])
})

test('a file without events leads to the one that has them', async () => {
  const shared = { name: 'c9997.hkx', link: 'behavior/select/c2010/c9997.hkx' }
  const { sent } = await setup(Contents, { contents: 'Events', events: 0, shared }, { 'project/navigate': nothing })
  await screen.getByRole('button', { name: 'Open c9997.hkx' }).click()
  await expect.poll(() => sent('project/navigate')).toHaveLength(1)
})

test('modifiers are filtered by their class', async () => {
  const { sent } = await setup(Contents, { contents: 'Modifiers' })
  await expect.element(screen.getByText('HAVOK_Modifiers_Disabled_Tag')).toBeVisible()
  await screen.getByRole('combobox').click()
  await expect.element(screen.getByRole('option', { name: 'All types (3)' })).toBeVisible()
  await screen.getByRole('option', { name: 'hkbTwistModifier (2)' }).click()
  await expect.poll(() => args(sent('list/refresh'))).toMatchObject({ class: 'hkbTwistModifier' })
})

test('a file is compared again after an edit, once for each', async () => {
  const { sent, changed } = await setup(Contents, { uncompared: 0 })
  await expect.poll(() => sent('behavior/changes/load')).toHaveLength(1)
  changed({ uncompared: 1 })
  changed({ uncompared: 2 })
  await expect.poll(() => sent('behavior/changes/load')).toHaveLength(2)
  changed({ uncompared: null })
  await new Promise((resolve) => setTimeout(resolve, 700))
  expect(sent('behavior/changes/load')).toHaveLength(2)
})
