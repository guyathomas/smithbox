import type { Component } from 'svelte'
import { expect, test } from 'vitest'
import { page as screen } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { ApiError } from '$lib/api'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import type {
  BehaviorEditField,
  BehaviorObjectsFound,
  BehaviorScanInfo,
  BehaviorTemplateInfo,
  BehaviorTemplatePlan,
} from '../../bindings/ed-havok/behavior_tools'
import type { BehaviorViewInfo } from '../../bindings/ed-havok/behavior_ui'
import Panel from '../hkx/Panel.test.svelte'
import Bookmarks from './tools/Bookmarks.svelte'
import MassEdit from './tools/MassEdit.svelte'
import Problems from './tools/Problems.svelte'
import Search from './tools/Search.svelte'
import Templates from './tools/Templates.svelte'
import VariableAssignment from './tools/VariableAssignment.svelte'

setTexts({
  HAVOK_SearchView_Count: '{0} found',
  HAVOK_ProblemsView_Count: '{0} problems',
  HAVOK_VarAssign_Apply: 'Link ({0})',
  HAVOK_Templates_Apply: 'Add ({0})',
})

const nothing = () => null
const info = { doc: 6, contents: 'Outline', jumps: 0, modifiers: [] } as unknown as BehaviorViewInfo
const scan: BehaviorScanInfo = {
  run: 1,
  state: 'Done',
  scope: 'Binder',
  doc: null,
  count: 2,
  files: 1,
  notes: [],
  failed: [],
}
const found: BehaviorObjectsFound = {
  id: 4,
  query: {
    inBinder: false,
    kind: 'All',
    class: '',
    name: '',
    animation: '',
    machine: '',
    conditions: [],
    exact: false,
  },
  count: 2,
  files: 1,
  searched: 1,
  failed: [],
  isStale: false,
}

let project = 7400
async function setup(of: Component<Record<string, never>>, handlers: MockHandlers) {
  await screen.viewport(900, 750)
  const rows = (...texts: string[]) =>
    texts.map((text, index) => ({ id: index + 1, cells: ['c2010', text, 'State A'] }))
  const lists = fakeLists({
    'behavior/scan/results': rows('Event W_Idle', 'Event W_Move'),
    'behavior/edit/matches': rows('a', 'b'),
    'behavior/mass-edit/changes': rows('speed: 1 -> 2'),
    'behavior/mass-edit/skips': [],
    'behavior/assign/rows': [],
  })
  const mock = mockBackend({
    ...lists.handlers,
    'behavior/view/info': () => info,
    'havok/view/info': nothing as never,
    'settings/get': () => ({}),
    ...handlers,
  })
  const id = ++project
  await render(Panel, { of, project: id, panel: 'behavior/tools' })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  return { mock, sent, id }
}

test('a search gets its text also by a click on the button', async () => {
  let last: BehaviorScanInfo = { ...scan, state: 'New', scope: null, count: 0 }
  const { sent } = await setup(Search, {
    'behavior/scan': () => last,
    'behavior/search': () => {
      last = scan
      return null
    },
  })
  const start = screen.getByRole('button', { name: 'HAVOK_SearchView_Search' })
  await start.click()
  expect(sent('behavior/search')).toEqual([])
  await screen.getByRole('textbox').first().fill('W_')
  await start.click()
  await expect.element(screen.getByText('Event W_Move')).toBeVisible()
  expect(sent('behavior/search')).toEqual([
    { view: 0, scope: 'Binder', search: { mode: 'Event', text: 'W_', exact: false } },
  ])
  await expect.element(screen.getByText('2 found')).toBeVisible()
  // What another scope has isn't known
  await screen.getByRole('radio', { name: 'HAVOK_Scope_All' }).click()
  await expect.element(screen.getByText('2 found')).not.toBeInTheDocument()
})

test('the shown file is checked at once, and not again when that fails', async () => {
  const { sent } = await setup(Problems, {
    'behavior/scan': () => ({ ...scan, state: 'New', scope: null, count: 0 }),
    'behavior/check': () => {
      throw new ApiError({ code: 'Invalid', message: 'no such file', details: null })
    },
  })
  await expect.element(screen.getByText('no such file')).toBeVisible()
  expect(sent('behavior/check')).toEqual([{ view: 0, scope: 'File' }])
  await screen.getByRole('button', { name: 'HAVOK_ProblemsView_Check' }).click()
  await expect.poll(() => sent('behavior/check')).toHaveLength(2)
})

test('a bookmark leads to its object and is removed', async () => {
  const bookmark = {
    binder: 'c2010',
    file: 'c9997.hkx',
    object: { class: 'hkbClipGenerator', name: 'a', ordinal: 0 },
    label: 'Clip a',
  }
  const { sent } = await setup(Bookmarks, {
    'behavior/bookmarks': () => [{ label: 'c2010/c9997.hkx', bookmarks: [bookmark] }],
    'behavior/bookmark/show': nothing,
    'behavior/bookmark/remove': nothing,
  })
  await screen.getByRole('button', { name: 'Clip a' }).click()
  expect(sent('behavior/bookmark/show')).toEqual([{ view: 0, bookmark }])
  await screen.getByRole('button', { name: 'HAVOK_Bookmarks_Remove_TT' }).click()
  await expect.poll(() => sent('behavior/bookmark/remove')).toEqual([{ view: 0, bookmark }])
})

const speed: BehaviorEditField = {
  name: 'speed',
  ty: 'Single',
  count: 2,
  kind: 'Number',
  operators: ['Set', 'Add'],
  options: [],
}

test('a mass edit applies the plan of what is written now', async () => {
  let plans = 10
  const { sent } = await setup(MassEdit, {
    'behavior/edit/found': () => found,
    'behavior/mass-edit/fields': () => [speed],
    'behavior/mass-edit/plan': ({ steps }) => {
      if (steps[0]?.value === 'x') throw new ApiError({ code: 'Invalid', message: 'x is no number', details: null })
      const changes = steps[0]?.value ? 2 : 0
      return { id: ++plans, changes, objects: changes, files: 1, unchanged: 0, bound: 0, skipped: 0 }
    },
    'behavior/mass-edit/apply': () => ({ objects: 2, files: 1 }),
  })
  await screen.getByRole('tab', { name: 'HAVOK_MassEdit_Tab_Edit' }).click()
  await screen.getByRole('combobox', { name: /^HAVOK_MassEdit_Step_Pick_Field/ }).click()
  await screen.getByRole('option', { name: 'm_speed' }).click()
  const value = screen.getByRole('textbox', { name: 'MAP_MassEditTool_Step_Value_Hint' })
  await value.fill('x')
  await value.element().blur()
  await expect.element(screen.getByText('x is no number')).toBeVisible()
  const tries = sent('behavior/mass-edit/plan').length
  await new Promise((done) => setTimeout(done, 200))
  expect(sent('behavior/mass-edit/plan')).toHaveLength(tries)
  await value.fill('2')
  await value.element().blur()
  await screen.getByRole('button', { name: 'HAVOK_MassEdit_Apply' }).click()
  await expect.poll(() => sent('behavior/mass-edit/apply')).toEqual([{ view: 0, plan: plans }])
  expect(sent('behavior/mass-edit/plan').at(-1)).toMatchObject({
    found: 4,
    steps: [{ field: 'speed', operator: 'Set', value: '2' }],
  })
})

test('a variable takes the type that suits the field', async () => {
  const { sent } = await setup(VariableAssignment, {
    'behavior/edit/found': () => ({ ...found, query: { ...found.query, kind: 'Clips' } }),
    'behavior/assign/choices': () => ({
      members: [
        { name: 'mode', ty: 'SByte', count: 2, suggested: 'VARIABLE_TYPE_INT8' },
        { name: 'playbackSpeed', ty: 'Single', count: 2, suggested: 'VARIABLE_TYPE_REAL' },
      ],
      variables: [{ name: 'Speed', ty: 'VARIABLE_TYPE_REAL' }],
      types: ['VARIABLE_TYPE_INT8', 'VARIABLE_TYPE_REAL'],
    }),
    'behavior/assign/plan': () => ({ id: 3, files: [], changes: 2 }),
    'behavior/assign/apply': () => ({ text: 'Linked 2', errors: [] }),
  })
  await screen.getByRole('tab', { name: 'HAVOK_VarAssign_Tab_Assign' }).click()
  const last = () => (sent('behavior/assign/plan').at(-1) as { settings: unknown } | undefined)?.settings
  const variable = screen.getByRole('textbox').first()
  await variable.fill('Swing')
  await variable.element().blur()
  await expect.poll(last).toEqual({
    variable: 'Swing',
    ty: 'VARIABLE_TYPE_REAL',
    initial: 1,
    create: true,
    member: 'playbackSpeed',
    replace: false,
  })
  await screen.getByRole('combobox', { name: /m_playbackSpeed/ }).click()
  await screen.getByRole('option', { name: /^m_mode/ }).click()
  await expect.poll(last).toMatchObject({ ty: 'VARIABLE_TYPE_INT8', initial: 0, member: 'mode' })
  await screen.getByRole('button', { name: /^Link \(2/ }).click()
  await expect.element(screen.getByText('Linked 2')).toBeVisible()
})

test('a template is planned again when its animations change', async () => {
  const number = { value: 600, min: -1, max: 999 }
  const group = { description: '', ids: '1, 2', count: 2 }
  const template: BehaviorTemplateInfo = {
    name: 'Ash of War',
    description: '',
    isFromProject: false,
    isState: false,
    category: number,
    reference: { ...number, value: -1 },
    needsReference: false,
    groups: [
      { ...group, name: 'Regular', isDefault: true },
      { ...group, name: 'Charge', isDefault: false },
    ],
    first: number,
    count: number,
    step: number,
  }
  const plan = (adds: number): BehaviorTemplatePlan => ({
    otherFile: null,
    what: { kind: 'Clips', category: 'a600', reference: 'a-1', inUse: 0, referenceInUse: 0, rows: [] },
    adds,
    notes: [],
    snippet: '',
  })
  const { sent } = await setup(Templates, {
    'behavior/templates/load': () => ({ templates: [template], errors: [], appFolder: '', projectFolder: '' }),
    'behavior/template/plan': ({ inputs }) => plan(inputs.groups.length * 2),
    'behavior/template/apply': () => 'Added them',
  })
  await expect.element(screen.getByRole('button', { name: 'Add (2)' })).toBeVisible()
  await screen.getByRole('checkbox', { name: 'Charge (2)' }).click()
  await screen.getByRole('button', { name: 'Add (4)' }).click()
  await expect.element(screen.getByText('Added them')).toBeVisible()
  expect(sent('behavior/template/apply')).toMatchObject([
    { view: 0, template: 0, inputs: { category: 600, groups: [0, 1], fromReference: false } },
  ])
  await screen.getByRole('checkbox', { name: 'Regular (2)' }).click()
  await screen.getByRole('checkbox', { name: 'Charge (2)' }).click()
  await expect.element(screen.getByRole('button', { name: 'Add (0)' })).toHaveAttribute('aria-disabled', 'true')
})
