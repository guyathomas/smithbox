import type { Component } from 'svelte'
import { expect, test, vi } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import type { FxViewInfo } from '../../bindings/ed-fx/ui_list'
import type {
  FxConditionPart,
  FxTreeInfo,
  FxTreeItem,
  FxValue,
  InspectedFxPart,
  ShownFxCurve,
} from '../../bindings/ed-fx/ui_tree'
import Panel from './Panel.test.svelte'
import CurveEditor from './tree/CurveEditor.svelte'
import EffectTree from './tree/EffectTree.svelte'
import { areaOf, rounded, ticks, zoomed } from './tree/graph'
import Inspector from './tree/Inspector.svelte'
import { readInteger, readNumber, stepped } from './tree/numbers'
import './tree/panels'

setTexts({
  FX_CurveEditor_Component: 'Component %d',
  FX_EffectTree_Inline_Confirm: 'Inline {0}: {1} nodes',
  FX_EffectTree_Open_Proxy: 'Open {0}',
  FX_EffectTree_State_Delete_Confirm: 'Delete state {0}?',
  FX_EffectTree_State_Delete_Into: '{0} exits lead to {1}',
  FX_EffectTree_State_Delete_Renumber: '{0} to {1} get other numbers',
  FX_EffectTree_Variant: '{0} / {1}',
  FX_EffectTree_Version: '{0} of {1}: {2}',
  FX_Inspector_Condition: '{0}. {1}',
  FX_Condition_State: 'state {0}',
  FX_Inspector_Resource_Browse_Row: '{0} in {1}',
  FX_Inspector_Resource_Import_Replaces: '{0} is in {1}',
  FX_Inspector_Resource_Missing: '{0} is missing',
  FX_Inspector_State_Header: 'State {0}',
})

const part = (item: number, kind: FxTreeItem['kind'], name: string, more: Partial<FxTreeItem> = {}): FxTreeItem => ({
  item,
  near: null,
  kind,
  name,
  index: 0,
  count: 1,
  isEditable: kind === 'Node',
  isHidden: false,
  note: '',
  proxy: null,
  isLevel: false,
  isFixed: false,
  isPreviewed: false,
  states: null,
  actionType: null,
  slot: null,
  ...more,
})
const parts = [
  part(40, 'State', 'State 0', { count: 2, isPreviewed: true }),
  part(41, 'State', 'State 1', { index: 1, count: 2 }),
  part(1, 'Node', 'Root', { isEditable: false }),
  part(2, 'Config', 'Basic Config', { states: [0], count: 2 }),
  part(3, 'Action', 'Model', { actionType: 605 }),
  part(4, 'Node', 'Proxy', { count: 2, proxy: { id: 900, name: 'f000000900', canOpen: true, refusal: null } }),
  part(5, 'Node', 'Sparks', { index: 1, count: 2, isHidden: true, note: 'all red' }),
]

const view: FxViewInfo = {
  isIndexed: true,
  error: null,
  count: 1,
  extension: '.fxr',
  isOlder: false,
  isScanned: true,
  shown: { doc: 1300, id: 300, name: 'f000000300', alias: '', revision: 1, error: null, versions: [] },
  picked: [],
  item: null,
  jumps: 0,
  row: 1300,
  heading: null,
}
const nothing = () => null
const changes = { docs: [1300], ids: 'All' as const, reveal: null, version: 2 }

let project = 950
async function setup(of: Component<Record<string, never>>, more: MockHandlers = {}, tree: Partial<FxTreeInfo> = {}) {
  await screen.viewport(1100, 750)
  const info: FxTreeInfo = {
    doc: 1300,
    isOlder: false,
    states: 2,
    variants: 1,
    variant: 0,
    canExtract: true,
    row: null,
    selected: null,
    ...tree,
  }
  const cells = (part: FxTreeItem) => [
    part.name,
    part.isHidden ? '1' : '',
    '',
    part.item === 1 ? 'This is wrong.' : '',
    part.note,
    JSON.stringify(part),
  ]
  const lists = fakeLists({
    'fx/tree': parts.map((part) => ({ id: part.item!, cells: cells(part), open: part.kind === 'Node' ? true : null })),
    'fx/resource/files': [
      { id: 0, cells: ['s00007', '7', '2', '1', ''] },
      { id: 1, cells: ['s00042', '42', '1', '', ''] },
    ],
  })
  const mock = mockBackend({
    ...lists.handlers,
    'fx/view/info': () => ({ ...view }),
    'fx/view/select-item': nothing,
    'fx/view/select-property': nothing,
    'fx/view/select-version': nothing,
    'fx/view/preview-state': nothing,
    'fx/view/go': nothing,
    'fx/tree/info': () => ({ ...info }),
    'fx/tree/clipboard': () => ({ item: 'f000000301', isStateAction: false, action: null }),
    'fx/tree/copy': nothing,
    'fx/tree/show': nothing,
    'fx/tree/fold': nothing,
    'fx/tree/edit': () => ({ changes, select: 77 }),
    'fx/tree/exits-into': () => 3,
    'fx/templates/list': () => ['Smoke'],
    'live/cancel': nothing,
    'settings/get': () => ({ FxEditor_Inspector_Show_Unknown: false }),
    ...more,
  })
  const id = ++project
  await render(Panel, { of, project: id })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  const change = () => mock.emit({ kind: 'view-changed', project: id, editor: 'fx', view: 0, change: 'Selection' })
  return { mock, lists, sent, info, change }
}
const item = (name: string | RegExp) => screen.getByRole('menuitem', { name })
const button = (name: string | RegExp) => screen.getByRole('button', { name })
const field = (name: string | RegExp) => screen.getByRole('textbox', { name })
const row = (text: string) => screen.getByRole('treeitem').filter({ hasText: text })
const edits = (sent: unknown[]) => sent.map((args) => (args as { edit: unknown }).edit)
async function type(name: string | RegExp, text: string) {
  await field(name).fill(text)
  await userEvent.keyboard('{Tab}')
}
async function choose(name: RegExp, option: string | RegExp) {
  await screen.getByRole('combobox', { name }).click()
  await screen.getByRole('option', { name: option }).click()
}

test('the tree hides nodes and says what is wrong', async () => {
  const { sent } = await setup(EffectTree)
  await expect.element(row('Root').getByRole('note', { name: 'This is wrong.' })).toBeVisible()
  await row('Sparks').getByRole('button', { name: 'FX_EffectTree_Show' }).click()
  await row('Proxy').getByRole('button', { name: 'FX_EffectTree_Hide' }).click()
  await row('Proxy')
    .getByRole('button', { name: 'FX_EffectTree_Hide' })
    .click({ modifiers: ['Alt'] })
  await button('FX_Cog_Show_All_Nodes').click()
  await vi.waitFor(() =>
    expect(sent('fx/tree/show')).toEqual([
      { view: 0, node: 5, how: 'Show' },
      { view: 0, node: 4, how: 'Hide' },
      { view: 0, node: 4, how: 'Solo' },
      { view: 0, node: null, how: 'Show' },
    ]),
  )
})

test('a part that has gone meanwhile is an empty row', async () => {
  const { lists, mock } = await setup(EffectTree)
  await expect.element(row('Root')).toBeVisible()
  lists.rows['fx/tree'] = [{ id: 99, cells: [''] }, ...lists.rows['fx/tree']!.slice(2)]
  const cause = { kind: 'Replace' } as const
  mock.emit({ kind: 'doc-changed', project, cause, version: 9, docs: [1300], ids: 'All' })
  await expect.element(row('State 1')).not.toBeInTheDocument()
  await expect.element(row('Root')).toBeVisible()
  await screen.getByRole('treeitem').first().click({ button: 'right' })
  await expect.element(screen.getByRole('menuitem')).not.toBeInTheDocument()
})

test('a node drag cannot reparent the same item number in another effect', async () => {
  const { mock, info, sent } = await setup(EffectTree)
  await screen.viewport(1300, 750)
  await expect.element(row('Sparks')).toBeVisible()
  mock.use({
    'fx/tree/info': ({ view }) => ({ ...info, doc: 1300 + view }),
    'fx/view/info': ({ view: id }) => ({ ...view, shown: { ...view.shown!, doc: 1300 + id } }),
  })
  const other = await render(Panel, { of: EffectTree, project, view: 1 })
  other.container.style.cssText = 'position: fixed; top: 0; right: 0'
  const there = screen.elementLocator(other.container).getByRole('treeitem').filter({ hasText: 'Proxy' })
  await row('Sparks').first().dropTo(there)
  await row('Sparks').first().dropTo(row('Proxy').first())
  await vi.waitFor(() =>
    expect(sent('fx/tree/edit')).toEqual([{ view: 0, doc: 1300, edit: { kind: 'reparent', node: 5, parent: 4 } }]),
  )
})

test('changing the effect in the same view cancels a pending node drop', async () => {
  const { info, change, sent } = await setup(EffectTree)
  await expect.element(row('Sparks')).toBeVisible()
  screen.getByRole('tree').element().setPointerCapture = () => {}
  const source = row('Sparks').element()
  const start = centre(source)
  const target = centre(row('Proxy').element())
  press('pointerdown', source, start.x, start.y, { buttons: 1 })
  press('pointermove', source, target.x, target.y, { buttons: 1 })
  await expect.element(row('Proxy')).toHaveClass('into')

  // The new effect has the same node numbers and a variant picker.
  info.doc = 1301
  info.variants = 2
  change()
  await expect.element(screen.getByRole('combobox', { name: /^FX_EffectTree_Header/ })).toBeVisible()
  const end = centre(row('Proxy').element())
  press('pointerup', row('Proxy').element(), end.x, end.y)
  expect(sent('fx/tree/edit')).toEqual([])
})

test('the menu of a node changes the tree', async () => {
  const { sent } = await setup(EffectTree)
  await row('Sparks').click({ button: 'right' })
  await item(/^FX_EffectTree_Paste_Child/).click()
  await vi.waitFor(() => expect(edits(sent('fx/tree/edit'))).toEqual([{ kind: 'pasteChild', node: 5 }]))
  // What is new is selected
  await vi.waitFor(() => expect(sent('fx/view/select-item')).toContainEqual({ view: 0, item: 77 }))
  await row('Sparks').click({ button: 'right' })
  await item(/^FX_EffectTree_Add_Template/).hover()
  await item('Smoke').click()
  await vi.waitFor(() =>
    expect(edits(sent('fx/tree/edit')).at(-1)).toEqual({ kind: 'addTemplate', node: 5, name: 'Smoke' }),
  )
  await row('Proxy').click({ button: 'right' })
  await item('Open f000000900').click()
  await vi.waitFor(() => expect(sent('fx/view/go')).toEqual([{ view: 0, id: 900, place: null }]))
})

test('a config gets another state, and its slots what the effects have', async () => {
  const slot = {
    name: 'Appearance',
    actionType: 605,
    canBeEmpty: true,
    choices: [
      { actionType: 605, name: 'Model', description: 'A model', example: 300 },
      { actionType: 603, name: 'Billboard', description: 'A picture', example: 301 },
    ],
  }
  const { sent } = await setup(EffectTree, { 'fx/tree/slots': () => [slot] })
  await row('Basic Config').click({ button: 'right' })
  await item(/^FX_EffectTree_Slots/).hover()
  await item('Appearance: Model').hover()
  await screen.getByRole('menuitemcheckbox', { name: 'Billboard (603)' }).click()
  await vi.waitFor(() =>
    expect(edits(sent('fx/tree/edit'))).toEqual([{ kind: 'setSlot', config: 2, slot: 0, actionType: 603 }]),
  )
})

test('a state is deleted after a question', async () => {
  const { sent } = await setup(EffectTree)
  await row('State 0').click({ button: 'right' })
  await item(/^FX_EffectTree_State_Delete/).click()
  const dialog = screen.getByRole('dialog')
  await expect.element(dialog.getByText('Delete state 0?')).toBeVisible()
  await expect.element(dialog.getByText('3 exits lead to 0')).toBeVisible()
  await expect.element(dialog.getByText('1 to 1 get other numbers')).toBeVisible()
  await expect.element(dialog.getByText('FX_EffectTree_State_Delete_Start')).toBeVisible()
  await dialog.getByRole('button', { name: 'FX_EffectTree_State_Delete' }).click()
  await vi.waitFor(() => expect(edits(sent('fx/tree/edit'))).toEqual([{ kind: 'delete', item: 40 }]))
  await expect.element(dialog).not.toBeInTheDocument()
})

test('templates, notes, and nodes of other effects', async () => {
  const { sent } = await setup(EffectTree, {
    'fx/templates/exists': ({ name }) => name === 'Smoke',
    'fx/templates/save': () => 'Smoke',
    'fx/notes/set': nothing,
    'fx/tree/proxy': () => ({ target: 900, exists: true, nodes: 4, refusal: null, differences: ['Lod'], freeId: 901 }),
    'fx/effects/in-binders': () => [{ path: '/sfx/common.ffxbnd.dcx', count: 1 }],
    'fx/effects/id': ({ id }) => ({ name: `f000000${id}`, doc: null, alias: '', isTaken: id === 300 }),
  })
  const dialog = screen.getByRole('dialog')
  await row('Sparks').click({ button: 'right' })
  await item(/^FX_EffectTree_Save_Template/).click()
  await field(/^FX_EffectTree_Template_Name/).fill('Smoke')
  await expect.element(dialog.getByText('FX_EffectTree_Template_Exists')).toBeVisible()
  await dialog.getByRole('button', { name: 'FX_EffectTree_Save' }).click()
  await vi.waitFor(() => expect(sent('fx/templates/save')).toEqual([{ doc: 1300, node: 5, name: 'Smoke' }]))
  await expect.element(dialog).not.toBeInTheDocument()

  await row('Sparks').click({ button: 'right' })
  await item(/^FX_EffectTree_Edit_Note/).click()
  await expect.element(field('FX_EffectTree_Edit_Note')).toHaveValue('all red')
  await field('FX_EffectTree_Edit_Note').fill('blue')
  await dialog.getByRole('button', { name: 'FX_EffectTree_Save' }).click()
  await vi.waitFor(() => expect(sent('fx/notes/set')).toEqual([{ doc: 1300, node: 5, text: 'blue' }]))
  await expect.element(dialog).not.toBeInTheDocument()

  await row('Proxy').click({ button: 'right' })
  await item(/^FX_EffectTree_Inline_Proxy/).click()
  await expect.element(dialog.getByText('Inline f000000900: 4 nodes')).toBeVisible()
  await expect.element(dialog.getByText('FX_EffectTree_Proxy_Diff_Lod')).toBeVisible()
  await dialog.getByRole('button', { name: 'FX_EffectTree_Inline_Proxy' }).click()
  await vi.waitFor(() => expect(edits(sent('fx/tree/edit'))).toEqual([{ kind: 'inlineProxy', node: 4 }]))
  await expect.element(dialog).not.toBeInTheDocument()

  await row('Sparks').click({ button: 'right' })
  await item(/^FX_EffectTree_Extract/).click()
  await expect.element(field('FX_EffectTree_Extract_Id')).toHaveValue('901')
  const extract = dialog.getByRole('button', { name: 'FX_EffectTree_Extract_Confirm' })
  await field('FX_EffectTree_Extract_Id').fill('300')
  await expect.element(extract).toBeDisabled()
  await field('FX_EffectTree_Extract_Id').fill('905')
  await expect.element(extract).toBeEnabled()
  await extract.click()
  await vi.waitFor(() => expect(edits(sent('fx/tree/edit')).at(-1)).toEqual({ kind: 'extract', node: 5, id: 905 }))
})

test('versions and the effects in one file are chosen over the tree', async () => {
  const versions = [
    { doc: 1300, label: 'common' },
    { doc: 1310, label: 'm01' },
  ]
  const { sent } = await setup(
    EffectTree,
    {
      'fx/view/info': () => ({ ...view, shown: { ...view.shown!, versions } }),
      'fx/view/select-variant': nothing,
    },
    { variants: 3, isOlder: true },
  )
  await choose(/^FX_Window_Effect_List/, '2 of 2: m01')
  await vi.waitFor(() => expect(sent('fx/view/select-version')).toEqual([{ view: 0, doc: 1310 }]))
  await choose(/^FX_EffectTree_Header/, '3 / 3')
  await vi.waitFor(() => expect(sent('fx/view/select-variant')).toEqual([{ view: 0, variant: 2 }]))
  await expect.element(row('Sparks').getByRole('button', { name: /^FX_EffectTree/ })).not.toBeInTheDocument()
})

// ---- The inspector

const value = (index: number, name: string, content: FxValue['content'], more: Partial<FxValue> = {}): FxValue => ({
  index,
  name,
  label: name,
  tip: '',
  isUnknown: false,
  isStored: true,
  content,
  types: [],
  modifiers: [],
  ...more,
})
const file = {
  kind: 'Model' as const,
  textureType: null,
  file: 's00008.flver',
  state: 'Missing' as const,
  canBrowse: true,
  canImport: true,
  hasAnimation: true,
  extensions: ['flver'],
}
const action = (values: FxValue[]): InspectedFxPart => ({
  kind: 'Action',
  title: 'Model (605)',
  slot: 'Appearance',
  description: 'A model.',
  rawReason: null,
  values,
  property: null,
  raw: null,
})
const inspect = (content: InspectedFxPart, more: MockHandlers = {}) =>
  setup(Inspector, {
    'fx/inspector': () => ({ doc: 1300, item: 3, content }),
    'fx/value/set': () => changes,
    'fx/exit/set': () => changes,
    ...more,
  })
const values = (sent: unknown[]) =>
  sent.map((args) => {
    const { path, value, isLive } = args as { path: { index: number }; value: unknown; isLive: boolean }
    return [path.index, value, isLive]
  })

test('values are edited by what they are', async () => {
  const { sent } = await inspect(
    action([
      value(0, 'Loops', { kind: 'Flag', value: false }),
      value(1, 'Blend', { kind: 'Choice', value: 2, choices: [{ name: 'Add (4)', value: 4, description: null }] }),
      value(2, 'Count', { kind: 'Integer', value: 5 }),
      value(3, 'Offset', { kind: 'Numbers', values: [1, 2.5, 3], isColor: false, isCurve: false }),
      value(4, 'Tint', { kind: 'Numbers', values: [1, 0, 0, 1], isColor: true, isCurve: true }),
      value(5, 'Size', { kind: 'Curve', summary: 'Linear, 2 keys', keys: ['0: 1', '1: 2'] }),
      value(6, 'Odd', { kind: 'Integer', value: 1 }, { isUnknown: true }),
    ]),
  )
  await screen.getByRole('checkbox', { name: 'Loops' }).click()
  await choose(/^Blend/, 'Add (4)')
  await type('Count', '1.5')
  await expect.element(screen.getByText('PROPS_Invalid_Integer')).toBeVisible()
  await type('Count', '-7')
  // The second is left before the answer for the first
  await field('Offset 2').fill('4')
  await field('Offset 3').fill('0.125')
  await userEvent.keyboard('{Tab}')
  await type('Tint 4', '0.5')
  await vi.waitFor(() =>
    expect(values(sent('fx/value/set'))).toEqual([
      [0, { kind: 'Numbers', value: [1] }, false],
      [1, { kind: 'Numbers', value: [4] }, false],
      [2, { kind: 'Numbers', value: [-7] }, false],
      [3, { kind: 'Numbers', value: [1, 4, 3] }, false],
      [3, { kind: 'Numbers', value: [1, 4, 0.125] }, false],
      [4, { kind: 'Constant', value: [1, 0, 0, 0.5] }, false],
    ]),
  )
  await button('Linear, 2 keys').click()
  await button('Tint').first().click()
  await vi.waitFor(() =>
    expect(sent('fx/view/select-property')).toEqual([
      { view: 0, name: 'Size' },
      { view: 0, name: 'Tint' },
    ]),
  )
  await expect.element(screen.getByText('FX_Inspector_Unknown_Header')).toBeVisible()
  await expect.element(field('Odd')).not.toBeInTheDocument()
})

test('a model is typed, picked and imported', async () => {
  const { sent } = await inspect(
    action([value(7, 'Model', { kind: 'Resource', value: 8, resource: file, isCurve: false })]),
    {
      'fx/resource/id': ({ text }) => (text === 's00009.flver' ? 9 : null),
      'platform/pick-file': () => 'C:\\mods\\s00042.flver',
      'fx/resource/suggest': () => ({ id: 42, free: 1000 }),
      'fx/resource/plan': ({ id, kind }) => ({
        file: `${kind} ${id}`,
        replaces: id === 8 ? 2 : 0,
        binders: ['common'],
      }),
      'fx/resource/import': () => 's00042.flver',
    },
  )
  await expect.element(screen.getByText('s00008.flver is missing')).toBeVisible()
  await type('Model', 'nothing')
  await expect.element(screen.getByText('FX_Inspector_Resource_Invalid')).toBeVisible()
  await type('Model', 's00009.flver')
  await button('FX_Inspector_Resource_Browse').click()
  await button(/^s00007 in 2/).click()
  await expect.element(screen.getByRole('dialog')).not.toBeInTheDocument()

  await button('FX_Inspector_Resource_Import').click()
  await expect.element(screen.getByText('Model 42')).toBeVisible()
  await button('FX_Inspector_Resource_Import_Current').click()
  await expect.element(screen.getByText('Model 8 is in 2')).toBeVisible()
  await field('FX_Inspector_Resource_Import_Id').fill('0')
  await expect.element(button('FX_Inspector_Resource_Import_Apply')).toBeDisabled()
  await button('FX_Inspector_Resource_Import_Free').click()
  await button('FX_Inspector_Resource_Import_Apply').click()
  await expect.element(screen.getByRole('dialog')).not.toBeInTheDocument()
  // Its animation gets the number of the model, and the value stays
  await button('FX_Inspector_Resource_Import_Model_Animation').click()
  await expect.element(screen.getByText('Animation 8 is in 2')).toBeVisible()
  await button('FX_Inspector_Resource_Import_Apply').click()
  await vi.waitFor(() => expect(sent('fx/resource/import')).toHaveLength(2))
  const resources = sent('fx/resource/import').map((args) => (args as { resource: object }).resource)
  expect(resources).toMatchObject([
    { kind: 'Model', id: 1000 },
    { kind: 'Animation', id: 8 },
  ])
  expect(values(sent('fx/value/set')).map(([, value]) => value)).toEqual([
    { kind: 'Numbers', value: [9] },
    { kind: 'Numbers', value: [7] },
    { kind: 'Numbers', value: [1000] },
  ])
})

const side = (kind: FxConditionPart['kind'], sideType: number | null, more: Partial<FxConditionPart> = {}) => ({
  kind,
  text: kind,
  operator: null,
  operators: [],
  value: null,
  index: 0,
  parts: [],
  isEditable: true,
  sideType,
  ...more,
})

test('the exits of a state', async () => {
  const condition = side('Compare', null, {
    operator: '<',
    operators: ['==', '<'],
    parts: [side('External', -3, { index: 5 }), side('Number', -4, { value: 1.5 })],
  })
  const exits = [
    { item: 46, name: 'first', target: -1, condition, isEditable: true },
    { item: 47, name: 'second', target: 9, condition, isEditable: true },
  ]
  const state = { item: 44, index: 1, isNewer: true, changed: 2, states: 2, exits, exit: 46, actions: [] }
  const { sent } = await inspect({ kind: 'State', ...state })
  const first = screen.getByRole('region', { name: 'first' })
  await expect.element(first.getByText('1. first')).toBeVisible()
  await expect.element(screen.getByText('FX_Inspector_Condition_Target_Missing')).toBeVisible()
  await first.getByRole('textbox', { name: /External$/ }).fill('12')
  await first.getByRole('textbox', { name: /Literal$/ }).fill('0.25')
  await userEvent.keyboard('{Tab}')
  await first.getByRole('combobox', { name: /^FX_Inspector_Condition_Target/ }).click()
  await screen.getByRole('option', { name: 'state 1' }).click()
  await first.getByRole('combobox', { name: /^FX_Inspector_Condition_Left/ }).click()
  await screen.getByRole('option', { name: 'FX_Operand_Type_StateTime' }).click()
  await first.getByRole('combobox', { name: /^FX_Inspector_Condition_Operator/ }).click()
  await screen.getByRole('option', { name: '==' }).click()
  await vi.waitFor(() =>
    expect(edits(sent('fx/exit/set'))).toEqual([
      { kind: 'externalValue', part: [0], id: 12 },
      { kind: 'constant', part: [1], value: 0.25 },
      { kind: 'target', state: 1 },
      { kind: 'operand', part: [0], operandType: -1 },
      { kind: 'operator', part: [], operator: '==' },
    ]),
  )
  await first.getByRole('button', { name: 'FX_EffectTree_Move_Down' }).click()
  await first.getByRole('button', { name: 'FX_Inspector_Condition_Remove_TT' }).click()
  await button('FX_Inspector_Condition_Add').click()
  await vi.waitFor(() =>
    expect(edits(sent('fx/tree/edit'))).toEqual([
      { kind: 'move', item: 46, step: 1 },
      { kind: 'delete', item: 46 },
      { kind: 'addExit', state: 44 },
    ]),
  )
})

test('the conditions of the older games have parts in parts', async () => {
  const logic = side('Logic', null, {
    operator: '&&',
    operators: ['&&', '||'],
    parts: [
      side('Not', null, { parts: [side('Argument', null, { index: 3, value: 1 })] }),
      side('Compare', null, { isEditable: false, text: 'fixed', parts: [side('Number', null, { value: 8 })] }),
    ],
  })
  const exits = [{ item: 46, name: 'out', target: 0, condition: logic, isEditable: true }]
  const actions = [{ item: 60, name: 'Sound' }]
  const state = { item: 44, index: 0, isNewer: false, changed: 0, states: 1, exits, exit: null, actions }
  const { sent } = await inspect({ kind: 'State', ...state })
  await choose(/^FX_Inspector_Condition_Operator/, '||')
  await type('FX_Inspector_Expr_Argument 1', '4')
  await type('FX_Inspector_Expr_Number', '9')
  await vi.waitFor(() =>
    expect(edits(sent('fx/exit/set'))).toEqual([
      { kind: 'operator', part: [], operator: '||' },
      { kind: 'argument', part: [0, 0], index: 4, unknown: 1 },
      { kind: 'constant', part: [1, 0], value: 9 },
    ]),
  )
  await button('Sound').click()
  await vi.waitFor(() => expect(sent('fx/view/select-item')).toEqual([{ view: 0, item: 60 }]))
})

// ---- The curve editor

const curve: ShownFxCurve = {
  doc: 1300,
  action: 3,
  value: 5,
  title: 'Model: Size',
  description: null,
  argument: null,
  isConverted: false,
  isColor: false,
  isFixed: false,
  curve: {
    function: 'Linear',
    components: 1,
    repeats: false,
    constant: null,
    keys: [
      { position: 0, value: [0], before: null, after: null },
      { position: 1, value: [10], before: null, after: null },
    ],
    componentKeys: null,
  },
  duration: 0,
  functions: ['Constant', 'Linear', 'Bezier'],
  graph: { span: 1.25, lines: [[0, 5, 10, 10]], bands: [] },
  modifiers: [],
  modifierTypes: [{ type: 21, name: 'RandomDelta' }],
}
const showCurve = (shown: ShownFxCurve = curve, more: MockHandlers = {}) =>
  setup(CurveEditor, {
    'fx/curve': () => ({ ...shown }),
    'fx/curve/edit': () => changes,
    'fx/value/modifier': () => changes,
    ...more,
  })

test('the keys of a curve', async () => {
  const { sent } = await showCurve()
  await expect.element(screen.getByText('Model: Size')).toBeVisible()
  await type('FX_CurveEditor_Position 2', '2')
  await type('FX_CurveEditor_Value 1', '-1.5')
  await button('FX_CurveEditor_Add_Key').click()
  await button('FX_CurveEditor_Remove_Key_TT').nth(1).click()
  await screen.getByRole('checkbox', { name: /FX_CurveEditor_Loop/ }).click()
  await choose(/^FX_CurveEditor_Function_Header/, 'FX_Function_Bezier')
  await vi.waitFor(() =>
    expect(edits(sent('fx/curve/edit'))).toEqual([
      { kind: 'position', component: 0, key: 1, position: 2 },
      { kind: 'values', component: 0, key: 0, part: 'Value', values: [-1.5] },
      { kind: 'addKey', component: 0, position: null },
      { kind: 'removeKey', component: 0, key: 1 },
      { kind: 'loop', repeats: true },
      { kind: 'function', function: 'Bezier' },
    ]),
  )
})

const point = (key: string) => document.querySelector<SVGCircleElement>(`circle[data-key="${key}"]`)!
function press(type: string, target: Element, clientX: number, clientY: number, more: PointerEventInit = {}) {
  const event = new PointerEvent(type, {
    bubbles: true,
    cancelable: true,
    clientX,
    clientY,
    pointerId: 1,
    isPrimary: true,
    ...more,
  })
  target.dispatchEvent(event)
}
const centre = (element: Element) => {
  const box = element.getBoundingClientRect()
  return { x: box.x + box.width / 2, y: box.y + box.height / 2 }
}

test('a key is dragged in the graph', async () => {
  const moved = { ...curve, title: 'Moved' }
  // The live preview is off: the curve is only drawn
  const { sent } = await showCurve(curve, {
    'fx/curve': ({ edit }) => (edit ? { ...moved } : { ...curve }),
    'fx/curve/edit': ({ isLive }) => (isLive ? null : changes),
  })
  await vi.waitFor(() => expect(point('0 1')).toBeTruthy())
  const { x, y } = centre(point('0 1'))
  press('pointerdown', point('0 1'), x, y, { button: 0, buttons: 1 })
  press('pointermove', point('0 1'), x - 20, y + 20, { buttons: 1 })
  await expect.element(screen.getByText('Moved')).toBeVisible()
  expect(centre(point('0 1')).x).toBeCloseTo(x - 20, 0)
  press('pointerup', point('0 1'), x - 20, y + 20, { button: 0 })
  await vi.waitFor(() => expect(sent('fx/curve/edit').at(-1)).toMatchObject({ isLive: false }))
  const edit = edits(sent('fx/curve/edit')).at(-1) as { kind: string; key: number; position: number; value: number }
  expect(edit).toMatchObject({ kind: 'drag', component: 0, key: 1 })
  expect(edit.position).toBeLessThan(1)
  expect(edit.value).toBeLessThan(10)
  await expect.element(screen.getByText('Model: Size')).toBeVisible()

  // A double-click beside the keys adds one
  const graph = document.querySelector('svg[role="img"]')!
  const at = centre(graph)
  graph.dispatchEvent(new MouseEvent('dblclick', { bubbles: true, clientX: at.x, clientY: at.y }))
  await vi.waitFor(() => expect(edits(sent('fx/curve/edit')).at(-1)).toMatchObject({ kind: 'addKey', component: 0 }))
})

test('the graph is zoomed, moved and fitted', async () => {
  await showCurve()
  await vi.waitFor(() => expect(point('0 1')).toBeTruthy())
  const graph = document.querySelector('svg[role="img"]')!
  const before = centre(point('0 1'))
  const at = centre(graph)
  const wheel = { bubbles: true, cancelable: true, clientX: at.x, clientY: at.y, deltaY: -100 }
  graph.dispatchEvent(new WheelEvent('wheel', wheel))
  await vi.waitFor(() => expect(centre(point('0 1')).x).toBeGreaterThan(before.x + 5))
  await button('FX_CurveEditor_Graph_Fit').click()
  await vi.waitFor(() => expect(centre(point('0 1')).x).toBeCloseTo(before.x, 0))
})

test('a curve with keys for each component, and its modifiers', async () => {
  const key = (position: number, value: number) => ({ position, value: [value], before: [0], after: [0] })
  const { sent } = await showCurve({
    ...curve,
    curve: {
      ...curve.curve,
      function: 'ComponentHermite',
      components: 2,
      keys: [],
      componentKeys: [[key(0, 1)], [key(0, 2), key(3, 4)]],
    },
    graph: { span: 1, lines: [[0], [1]], bands: [{ name: 'RandomDelta X', component: 0, low: [0], high: [1] }] },
    modifiers: [
      {
        type: 21,
        name: 'RandomDelta',
        ranges: [{ name: 'Delta', values: [1, 2] }],
        seeds: [8, 9],
        external: null,
        factor: null,
      },
      {
        type: 38,
        name: 'ExternalValue1',
        ranges: [],
        seeds: [],
        external: 2,
        factor: { ...curve.curve, keys: [{ position: 1, value: [2], before: null, after: null }] },
      },
    ],
  })
  await choose(/^FX_CurveEditor_Keys_Header/, 'Component 1')
  await expect.element(field('FX_CurveEditor_Position 2')).toHaveValue('3')
  await type('FX_CurveEditor_Hermite_Angle1 2', '0.5')
  await vi.waitFor(() =>
    expect(edits(sent('fx/curve/edit'))).toEqual([
      { kind: 'values', component: 1, key: 1, part: 'Before', values: [0.5] },
    ]),
  )
  await type('Delta 2', '5')
  await type('FX_CurveEditor_Modifier_Seeds 2', '4294967295')
  await type('FX_CurveEditor_Modifier_External', '7')
  await type('FX_CurveEditor_Modifier_Factor 1 2', '3')
  await button('FX_CurveEditor_Remove_Modifier_TT').first().click()
  await choose(/^FX_CurveEditor_Add_Modifier/, 'RandomDelta')
  await vi.waitFor(() =>
    expect(edits(sent('fx/value/modifier'))).toMatchObject([
      { kind: 'range', index: 0, range: 0, values: [1, 5] },
      { kind: 'seed', index: 0, component: 1, seed: 4294967295 },
      { kind: 'externalValue', index: 1, id: 7 },
      { kind: 'factor', index: 1, curve: { keys: [{ position: 1, value: [3] }] } },
      { kind: 'remove', index: 0 },
      { kind: 'add', modifierType: 21 },
    ]),
  )
})

test('numbers', () => {
  expect(readNumber(' 1,5 ')).toBe(1.5)
  expect(() => readNumber('')).toThrow()
  expect(() => readInteger('4294967295')).toThrow()
  expect(readInteger('4294967295', 0, 0xffffffff)).toBe(4294967295)
  expect(stepped(1, 3, false)).toBe(1.03)
  expect(stepped(250, -1, false)).toBe(249)
  expect(stepped(7, 2, true)).toBe(9)
  expect(ticks({ low: 0, high: 1.25 }, 6)).toEqual([0, 0.5, 1])
  expect(ticks({ low: -0.3, high: 0.3 }, 6)).toEqual([-0.3, -0.2, -0.1, 0, 0.1, 0.2, 0.3])
  expect(ticks({ low: 1, high: 1 }, 6)).toEqual([])
  expect(zoomed({ low: 0, high: 10 }, 5, 0.5)).toEqual({ low: 2.5, high: 7.5 })
  expect(zoomed({ low: 5, high: 5.00005 }, 5, 0.5)).toEqual({ low: 5, high: 5.00005 })
  expect(rounded(1.23456, { low: 0, high: 1 }, 100)).toBe(1.235)
  expect(areaOf(curve)).toEqual({ time: { low: 0, high: 1.25 }, value: { low: -1, high: 11 } })
})
