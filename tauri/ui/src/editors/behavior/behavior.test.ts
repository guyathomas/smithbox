import type { Component } from 'svelte'
import { expect, test } from 'vitest'
import { page as screen } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import type {
  BehaviorActions,
  BehaviorFormView,
  BehaviorRegistration,
  BehaviorSelected,
  BehaviorViewInfo,
} from '../../bindings/ed-havok/behavior_ui'
import type { HavokViewInfo } from '../../bindings/ed-havok/editor_ui'
import Panel from '../hkx/Panel.test.svelte'
import Categories from './ui/Categories.svelte'
import Contents from './ui/Contents.svelte'

setTexts({
  HAVOK_EventView_Open_Shared: 'Open {0}',
  HAVOK_OutlineView_Shared: 'shared x{0}',
  HAVOK_Modifiers_All_Types: 'All types ({0})',
  HAVOK_BehaviorActions_Delete_Selected: 'Delete {0}',
  HAVOK_Register_Will_Add: 'Clips to add: {0}',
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
  isRegistering: false,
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
  picked: [61, 62],
}
const selector: BehaviorSelected = {
  ...clicked,
  contents: 'Outline',
  object: 12,
  label: 'Shared',
  names: [],
  picked: [12],
}
const none: BehaviorActions = { isBindable: true, bindings: [], modifiers: [] }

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
    'behavior/registration': [
      { id: 1, cells: ['a000_003050', '1', 'Add', '+Shared', 'Shared (OffsetNone): clip added', '1'] },
      { id: 2, cells: ['a077_777777', '', 'No_Selector', '', '', ''] },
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
    'behavior/view/edited': () => clicked,
    'behavior/changes/load': nothing,
    'behavior/bookmark': () => false,
    'behavior/scripts': () => ({ scripts: [], shown: 0, jump: null, canGoBack: false, unread: null }),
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

/** A dialog as Rust makes it: the second field follows the first. */
function form({ values }: { values: { [key in string]: string[] } }): BehaviorFormView {
  const name = values['name']?.[0] ?? 'Old'
  return {
    title: 'New Action',
    canApply: name !== 'Taken',
    isDeletion: false,
    items: [
      { kind: 'Heading', text: 'Template', tip: 'What it is like' },
      { kind: 'Field', key: 'name', label: 'State name', value: name, input: { kind: 'Text' }, tip: null, error: null },
      {
        kind: 'Field',
        key: 'event',
        label: 'Event',
        value: values['event']?.[0] ?? '-1',
        input: { kind: 'Name', of: 'Events', text: 'Pick an event' },
        tip: null,
        error: null,
      },
      { kind: 'Check', key: 'shared', label: 'Shared too', value: values['shared']?.[0] === '1', tip: null },
      { kind: 'Ticks', key: 'events', label: 'Missing', names: ['A', 'B'], ticked: values['events'] ?? ['A', 'B'] },
      {
        kind: 'Text',
        text: `Makes ${name}`,
        tone: 'Warning',
        tip: null,
        depth: 1,
        offer: { key: 'name', value: 'Free', label: 'Use Free', tip: '' },
      },
    ],
  }
}

test('a dialog sends what was changed in it', async () => {
  const { sent } = await setup(
    Contents,
    {},
    {
      'behavior/view/selected': () => selector,
      'behavior/actions': () => none,
      'behavior/form': form,
      'behavior/form/names': () => [{ value: '3', label: '3: W_Move' }],
      'behavior/form/apply': nothing,
    },
  )
  await screen.getByRole('treeitem').filter({ hasText: 'Shared' }).click({ button: 'right' })
  await screen.getByRole('menuitem', { name: 'HAVOK_NewAction_Menu' }).click()
  const dialog = screen.getByRole('dialog', { name: 'New Action' })
  const name = dialog.getByRole('textbox', { name: 'State name' })
  await name.fill('Taken')
  await dialog.getByRole('checkbox', { name: 'Shared too' }).click()
  await expect.element(dialog.getByText(/Makes Taken/)).toBeVisible()
  const apply = dialog.getByRole('button', { name: 'HAVOK_BehaviorActions_Apply' })
  await expect.element(apply).toHaveAttribute('aria-disabled', 'true')
  await dialog.getByRole('button', { name: 'Use Free' }).click()
  await expect.element(name).toHaveValue('Free')
  await dialog.getByRole('checkbox', { name: 'A', exact: true }).click()
  await dialog.getByRole('combobox', { name: /^Event/ }).click()
  await screen.getByRole('option', { name: '3: W_Move' }).click()
  await apply.click()
  const values = { name: ['Free'], shared: ['1'], events: ['B'], event: ['3'] }
  await expect
    .poll(() => sent('behavior/form/apply'))
    .toEqual([{ view: 0, form: { kind: 'NewAction', object: 12 }, values }])
  await expect.element(dialog).not.toBeInTheDocument()
})

test('the menu of a node has what can be done to it', async () => {
  const bindings = [{ object: 77, label: 'startTime <- Speed' }]
  const { sent } = await setup(
    Contents,
    {},
    {
      'behavior/view/selected': () => selector,
      'behavior/actions': () => ({ ...none, bindings }),
      'behavior/do': nothing,
      'behavior/copy': () => 1,
      'behavior/paste': () => 'Asks' as const,
      'behavior/form': form,
    },
  )
  const row = screen.getByRole('treeitem').filter({ hasText: 'Shared' })
  await row.click({ button: 'right' })
  await expect.element(screen.getByRole('menuitem', { name: 'HAVOK_BehaviorActions_Add_Animation' })).toBeVisible()
  await expect.element(screen.getByRole('menuitem', { name: /Duplicate_Selector/ })).toBeVisible()
  await expect
    .element(screen.getByRole('menuitem', { name: 'HAVOK_BehaviorActions_Clone_State' }))
    .not.toBeInTheDocument()
  await screen.getByRole('menuitem', { name: 'HAVOK_BehaviorActions_Remove_Binding' }).click()
  await screen.getByRole('menuitem', { name: 'startTime <- Speed' }).click()
  const action = { kind: 'RemoveBinding', object: 12, binding: 77 }
  await expect.poll(() => sent('behavior/do')).toEqual([{ view: 0, action }])

  await row.click({ button: 'right' })
  await screen.getByRole('menuitem', { name: /BehaviorActions_Copy( |$)/ }).click()
  await expect.poll(() => sent('behavior/copy')).toEqual([{ view: 0, objects: [12] }])
  // The copies are from another file
  await row.click({ button: 'right' })
  await screen.getByRole('menuitem', { name: /^HAVOK_BehaviorActions_Paste/ }).click()
  await expect.element(screen.getByRole('dialog')).toBeVisible()
  expect(sent('behavior/form')[0]).toMatchObject({ form: { kind: 'Paste', target: 12 } })
  await screen.getByRole('button', { name: 'INTERFACE_Message_Box_Cancel' }).click()
})

test('a menu says how many are deleted', async () => {
  const { sent } = await setup(
    Contents,
    { contents: 'Clips' },
    {
      'behavior/view/selected': () => ({ ...selector, contents: 'Clips' as const, picked: [31, 32] }),
      'behavior/actions': () => none,
      'behavior/form': form,
    },
  )
  await screen.getByRole('option').filter({ hasText: 'Twist' }).click({ button: 'right' })
  await screen.getByRole('menuitem', { name: /^Delete 2/ }).click()
  await expect.element(screen.getByRole('dialog')).toBeVisible()
  expect(sent('behavior/form')[0]).toMatchObject({ form: { kind: 'Delete', objects: [31, 32] } })
  await screen.getByRole('button', { name: 'INTERFACE_Message_Box_Cancel' }).click()
})

test('events are added and deleted by the buttons', async () => {
  const { sent } = await setup(Contents, { contents: 'Events', active: 41 }, { 'behavior/form': form })
  await screen.getByRole('button', { name: 'HAVOK_BehaviorActions_Add_Event' }).click()
  await screen.getByRole('button', { name: 'INTERFACE_Message_Box_Cancel' }).click()
  await screen.getByRole('button', { name: 'HAVOK_BehaviorActions_Delete_Event' }).click()
  await expect.poll(() => sent('behavior/form')).toHaveLength(2)
  expect(sent('behavior/form').map((asked) => (asked as { form: unknown }).form)).toEqual([
    { kind: 'AddEvent' },
    { kind: 'DeleteEvents', events: [61, 62] },
  ])
  await screen.getByRole('button', { name: 'INTERFACE_Message_Box_Cancel' }).click()
})

test('animations of a time act are registered', async () => {
  const about: BehaviorRegistration = {
    character: 'c2010',
    files: [
      { value: '3', label: 'c9997.hkx' },
      { value: '4', label: 'c2010.hkx' },
    ],
    file: 3,
    animations: 2,
    toAdd: 1,
    registered: 0,
    notAdmitted: 0,
    noSelector: 1,
    clips: 1,
  }
  const { sent, changed } = await setup(
    Contents,
    { isRegistering: true },
    {
      'behavior/registration/info': () => about,
      'behavior/registration/include': nothing,
      'behavior/registration/file': nothing,
      'behavior/registration/apply': () => changed({ isRegistering: false }) ?? null,
    },
  )
  const dialog = screen.getByRole('dialog', { name: 'HAVOK_Register_Title' })
  await expect.element(dialog.getByText('Clips to add: 1')).toBeVisible()
  await dialog.getByRole('checkbox', { name: 'a000_003050' }).click()
  await expect.poll(() => sent('behavior/registration/include')).toEqual([{ view: 0, row: 1, included: false }])
  await dialog.getByRole('checkbox', { name: 'HAVOK_Register_Show_No_Selector' }).click()
  await expect.poll(() => args(sent('list/refresh'))).toMatchObject({ noSelector: true, registered: false })
  await dialog.getByRole('combobox').click()
  await screen.getByRole('option', { name: 'c2010.hkx' }).click()
  await expect.poll(() => sent('behavior/registration/file')).toEqual([{ view: 0, file: 4 }])
  await dialog.getByRole('button', { name: 'HAVOK_BehaviorActions_Apply' }).click()
  await expect.poll(() => sent('behavior/registration/apply')).toEqual([{ view: 0, all: false }])
  await expect.element(dialog).not.toBeInTheDocument()
})
