import { expect, test, vi } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import type { Component } from 'svelte'
import { ApiError } from '$lib/api'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import type {
  MapEditableField,
  MapMassEditFilter,
  MapMassEditState,
  MapQuery,
  MapQueryScope,
  MapSearchState,
} from '../../../bindings/ed-maptools/query'
import Panel from '../Panel.test.svelte'
import { sharedOf } from '../ui/shared.svelte'
import { searchField, searchMaps } from './find'
import MassEdit from './MassEdit.svelte'
import SearchTool from './SearchTool.svelte'
import { formsOf, MassEditForm, SearchForm } from './state.svelte'

setTexts({
  MAP_SearchTool_Results: '{0} results',
  MAP_MassEditTool_Matches: '{0} objects',
  MAP_MassEditTool_Matches_Maps: 'in {0} maps',
  MAP_MassEditTool_Step_Field_Count: '({0} have it)',
  MAP_MassEditTool_Changes_Summary: '{0} changes to {1} objects in {2} maps.',
  MAP_MassEditTool_Unloaded_Warning: '{0} maps are not loaded',
  MAP_MassEditTool_Applied: 'Applied to {0} objects.',
  MAP_MassEditTool_Applied_Written: 'Wrote {0} maps.',
  MAP_MassEditTool_Applied_Failed: '{0} failed: {1}',
  MAP_MassEditTool_Deleted: 'Deleted {0} objects.',
  MAP_MassEditTool_Edit_Confirm: 'Edit {0} objects?',
  MAP_MassEditTool_Delete_Confirm: 'Delete {0} objects?',
})

const field = (path: string, more: Partial<MapEditableField>): MapEditableField => ({
  path,
  name: null,
  typeName: 'Single',
  kind: 'Number',
  count: 3,
  operators: ['Set', 'Add'],
  options: [],
  ...more,
})
const fields = [
  field('GameEditionDisable', { kind: 'Bool', count: 1, operators: ['Set', 'Toggle'] }),
  field('ModelName', { kind: 'Text', name: 'Model', operators: ['Set', 'Replace'] }),
  field('Position', { kind: 'Vector' }),
  field('Shape', { kind: 'Unsupported', operators: [] }),
]
const noQuery: MapQuery = {
  map: '',
  category: 'All',
  type: '',
  name: '',
  field: '',
  comparison: 'Contains',
  value: '',
  value2: '',
  exact: false,
  ignoreDummies: false,
}

// What a view has is kept outside of its tools, so that each test has a project of its own
let project = 1800
async function setup(of: Component<Record<string, never>>, more: MockHandlers = {}) {
  await screen.viewport(900, 1000)
  const lists = fakeLists({
    'map/search': [{ id: 11, cells: ['m10  Enemy  c1000_9000', 'Limgrave'] }],
    'map/mass-edit/matches': [{ id: 21, cells: ['m10  Enemy  c1000_9000', ''] }],
    'map/mass-edit/changes': [{ id: 31, cells: ['c1000_9000  Position: 1,2,3 → 2,3,4', ''] }],
    'map/mass-edit/skips': [{ id: 41, cells: ['m10  Event  treasure', ''] }],
  })
  let id = 1
  let search: MapSearchState | null = null
  const none: MapMassEditState = { found: null, plan: null, applied: null }
  let state = none
  const found = (scope: MapQueryScope, filter: MapMassEditFilter) => ({
    id: id++,
    scope,
    filter,
    matches: 3,
    maps: 2,
    unloaded: scope === 'AllMaps' ? ['m11_00_00_00'] : [],
    stale: false,
    fields,
    failed: [],
  })
  const applied = {
    count: 2,
    stale: 0,
    otherView: 0,
    written: 0,
    failed: [],
    unsaved: false,
    cancelled: false,
  }
  const mock = mockBackend({
    ...lists.handlers,
    'settings/get': () => ({}),
    'map/query/unavailable': () => null,
    'map/query/fields': () => null,
    'map/search/state': () => search,
    'map/search/shown': () => 1,
    'map/search/clear': () => (search = null),
    'map/search/run': ({ query, scope }) =>
      (search = { run: id++, query, scope, listed: 3, more: false, cancelled: false, failed: [] }),
    'map/mass-edit/state': () => state,
    'map/mass-edit/shown': () => 1,
    'map/mass-edit/clear': () => {
      state = none
      return null
    },
    'map/mass-edit/find': ({ scope, filter }) => (state = { found: found(scope, filter), plan: null, applied: null }),
    'map/mass-edit/plan': ({ steps }) => {
      const skips = [{ reason: 'Has no field', count: 1 }]
      const unloaded = state.found?.unloaded ?? []
      const plan = { id: id++, steps, changes: 2, objects: 2, maps: 1, unchanged: 0, skips, unloaded }
      return (state = { ...state, plan })
    },
    'map/mass-edit/apply': () =>
      (state = {
        ...state,
        plan: null,
        applied: { ...applied, action: 'Edit', written: 1, failed: [{ map: 'm12', error: 'It is read-only' }] },
      }),
    'map/mass-edit/delete': () => (state = { ...state, plan: null, applied: { ...applied, action: 'Delete' } }),
    ...more,
  })
  const own = ++project
  const page = await render(Panel, { of, project: own })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  const button = (name: string) => page.getByRole('button', { name, exact: true })
  const textbox = (name: string) => page.getByRole('textbox', { name, exact: true })
  const choose = async (combo: string, option: string | RegExp) => {
    await page.getByRole('combobox', { name: new RegExp(`^${combo}`) }).click()
    await screen.getByRole('option', { name: option, exact: true }).click()
  }
  return { mock, page, sent, button, textbox, choose, project: own }
}

const editTab = 'MAP_MassEditTool_Tab_Edit'
const dialog = screen.getByRole('alertdialog').or(screen.getByRole('dialog'))

test('leaving a field with another text starts one search', async () => {
  const { page, sent, button, textbox, choose, project } = await setup(SearchTool)
  await expect.element(button('MAP_SearchTool_Search')).toBeDisabled()
  await expect.element(textbox('MAP_SearchTool_Map')).not.toBeInTheDocument()
  await textbox('MAP_SearchTool_Name').fill('c1000')
  await userEvent.keyboard('{Enter}')
  await expect.element(page.getByText('3 results')).toBeVisible()
  const query = { ...noQuery, name: 'c1000' }
  expect(sent('map/search/run')).toEqual([{ view: 0, mode: 'Local', scope: 'SelectedMap', query }])

  // What a click selects is shown in the contents
  await page.getByRole('option', { name: /c1000_9000/ }).click()
  await vi.waitFor(() => expect(sharedOf(project).wanted[0]).toEqual({ object: null }))
  expect(sent('list/select')).toHaveLength(1)

  // Once there are results, another list looks again
  await choose('MAP_SearchTool_Category', 'MAP_SearchTool_Category_Parts')
  await vi.waitFor(() => expect(sent('map/search/run')).toMatchObject([{}, { query: { category: 'Parts' } }]))
})

test('without a map only loaded ones or all can be searched', async () => {
  const { page, sent, choose, textbox, button } = await setup(SearchTool, {
    'map/query/unavailable': ({ scope }) => (scope === 'SelectedMap' ? 'No map is shown' : null),
  })
  await expect.element(page.getByText('No map is shown')).toBeVisible()
  await textbox('MAP_SearchTool_Name').fill('c1000')
  await userEvent.keyboard('{Tab}')
  await expect.element(button('MAP_SearchTool_Search')).toBeDisabled()
  expect(sent('map/search/run')).toEqual([])
  await choose('MAP_SearchTool_Scope', 'MAP_SearchTool_Scope_Loaded_Maps')
  await expect.element(page.getByText('No map is shown')).not.toBeInTheDocument()

  await page.getByRole('tab', { name: 'EDITOR_Search_Tab_Global' }).click()
  await textbox('MAP_SearchTool_Map').fill('m10')
  await userEvent.keyboard('{Tab}')
  await vi.waitFor(() =>
    expect(sent('map/search/run')).toMatchObject([
      { mode: 'Global', scope: 'AllMaps', query: { map: 'm10', name: '' } },
    ]),
  )
  await expect.element(page.getByText('3 results')).toBeVisible()
  await button('MAP_SearchTool_Clear').click()
  await expect.element(textbox('MAP_SearchTool_Map')).toHaveValue('')
  await expect.element(page.getByText('3 results')).not.toBeInTheDocument()
})

test('why a search failed', async () => {
  const refuse = () => {
    throw new ApiError({ code: 'Refused', message: 'It is broken', details: null })
  }
  const { page, textbox } = await setup(SearchTool, { 'map/search/run': refuse })
  await textbox('MAP_SearchTool_Type').fill('Enemy')
  await userEvent.keyboard('{Enter}')
  await expect.element(page.getByText('It is broken')).toBeVisible()
})

test('a field is picked from those of the selected object', async () => {
  const of = [
    { path: 'EntityID', name: 'Entity ID', value: '1000800' },
    { path: 'Position', name: null, value: '1,2,3' },
  ]
  const { button, textbox, sent } = await setup(SearchTool, {
    'map/query/fields': () => ({ object: 'c1000_9000', typeName: 'Enemy', fields: of }),
  })
  await button('MAP_SearchTool_Field_Pick_TT').click()
  await dialog.getByRole('textbox').fill('entity')
  await expect.element(dialog.getByText(/^Position/)).not.toBeInTheDocument()
  await dialog.getByRole('button', { name: /EntityID/ }).click()
  await expect.element(textbox('MAP_SearchTool_Field')).toHaveValue('EntityID')
  await vi.waitFor(() => expect(sent('map/search/run')).toMatchObject([{ query: { field: 'EntityID' } }]))
})

test('sending a search to Mass Edit finds the same', async () => {
  const { button, page, sent, textbox } = await setup(SearchTool)
  await textbox('MAP_SearchTool_Value').fill('100')
  await userEvent.keyboard('{Enter}')
  await expect.element(page.getByText('3 results')).toBeVisible()
  await button('MAP_SearchTool_Send_To_Mass_Edit').click()
  const conditions = [{ field: '', comparison: 'Contains', value: '100', value2: '' }]
  await vi.waitFor(() =>
    expect(sent('map/mass-edit/find')).toMatchObject([{ view: 0, scope: 'SelectedMap', filter: { conditions } }]),
  )
})

test('the inputs of a search', () => {
  const form = new SearchForm('Local')
  form.map = 'm10'
  expect(form.hasQuery).toBe(false)
  form.condition.comparison = 'Between'
  form.condition.value2 = '5'
  expect(form.hasQuery).toBe(true)
  form.clear()
  expect(form.hasQuery).toBe(false)
})

test('menus fill in the search of all maps', () => {
  searchMaps(1700, 0, ['m10', 'm11'])
  searchMaps(1700, 0, ['m11', 'm12'])
  searchField(1700, 0, 'EntityGroupIDs[1]')
  const { mode, searches } = formsOf(1700, 0)
  expect(mode).toBe('Global')
  expect(searches.Global.query).toMatchObject({ map: 'm10|m11|m12', field: 'EntityGroupIDs[1]' })
})

test('what a search was for becomes the inputs of Mass Edit', () => {
  const form = new MassEditForm()
  const query: MapQuery = { ...noQuery, map: 'm10', type: 'Enemy', value: '5', exact: true }
  const state = { run: 1, query, listed: 1, more: false, cancelled: false, failed: [] }
  form.load({ ...state, scope: 'AllMaps' })
  // The whole text of a value
  const conditions = [{ field: '', comparison: 'Equals', value: '5', value2: '' }]
  const common = { map: 'm10', category: 'All', type: 'Enemy', name: '', exact: true, ignoreDummies: false }
  expect(form.scope).toBe('AllMaps')
  expect(form.filter).toEqual({ ...common, conditions })
  form.load({ ...state, query: { ...noQuery, name: 'c1000' }, scope: 'LoadedMaps' })
  expect(form.filter).toMatchObject({ map: '', name: 'c1000', conditions: [] })
})

test('changing the objects that were found', async () => {
  const { button, choose, page, sent, textbox } = await setup(MassEdit)
  await button('MAP_MassEditTool_Find').click()
  await expect.element(page.getByText('3 objects')).toBeVisible()
  await page.getByRole('tab', { name: editTab }).click()
  await expect.element(page.getByText('MAP_MassEditTool_Changes_No_Steps')).toBeVisible()
  await choose('MAP_MassEditTool_Step_Pick_Field', 'Position')
  await choose('MAPQRY_Operator', 'MAP_MassEditTool_Operator_Add')
  await textbox('MAP_MassEditTool_Step_Value_Hint').fill('1')
  await userEvent.keyboard('{Tab}')
  await expect.element(page.getByText('2 changes to 2 objects in 1 maps.')).toBeVisible()
  const step = { field: 'Position', operator: 'Add', value: '1', value2: '' }
  await vi.waitFor(() => expect(sent('map/mass-edit/plan').at(-1)).toEqual({ view: 0, steps: [step] }))
  await button('Has no field (1)').click()
  await expect.element(page.getByRole('option', { name: /treasure/ })).toBeVisible()
  // Only loaded maps, which has an undo
  await button('MAP_MassEditTool_Apply').click()
  await expect.element(page.getByText('Applied to 2 objects.')).toBeVisible()
  await expect.element(page.getByText('m12 failed: It is read-only')).toBeVisible()
  expect(sent('map/mass-edit/apply')).toMatchObject([{ unloaded: [] }])
})

test('maps that are not loaded are written after a question', async () => {
  const { button, choose, page, sent } = await setup(MassEdit)
  await choose('MAP_MassEditTool_Scope', 'MAP_MassEditTool_Scope_All_Maps')
  await button('MAP_MassEditTool_Find').click()
  await expect.element(page.getByText('3 objects in 2 maps')).toBeVisible()
  await page.getByRole('tab', { name: editTab }).click()
  await choose('MAP_MassEditTool_Step_Pick_Field', /^GameEditionDisable/)
  await choose('MAP_MassEditTool_Step_Pick_Value', 'True')
  await expect.element(page.getByText('1 maps are not loaded')).toBeVisible()
  await button('MAP_MassEditTool_Apply').click()
  await expect.element(dialog.getByText(/m11_00_00_00/)).toBeVisible()
  expect(sent('map/mass-edit/apply')).toEqual([])
  await dialog.getByRole('button', { name: 'MAP_MassEditTool_Apply', exact: true }).click()
  await expect.element(page.getByText('Wrote 1 maps.')).toBeVisible()
  expect(sent('map/mass-edit/apply')).toMatchObject([{ unloaded: ['m11_00_00_00'] }])
})

test('each kind of field has its own values', async () => {
  const { button, choose, page, sent, textbox } = await setup(MassEdit)
  await button('MAP_MassEditTool_Find').click()
  await expect.element(page.getByText('3 objects')).toBeVisible()
  await page.getByRole('tab', { name: editTab }).click()
  await choose('MAP_MassEditTool_Step_Pick_Field', 'ModelName (Model)')
  await choose('MAPQRY_Operator', 'MAP_MassEditTool_Operator_Replace')
  await textbox('MAP_MassEditTool_Step_Find_Hint').fill('L_')
  await textbox('MAP_MassEditTool_Step_Replace_Hint').fill('R_')
  await userEvent.keyboard('{Tab}')
  const replace = { field: 'ModelName', operator: 'Replace', value: 'L_', value2: 'R_' }
  await vi.waitFor(() => expect(sent('map/mass-edit/plan').at(-1)).toMatchObject({ steps: [replace] }))
  // What another kind can't do is set again
  await choose('MAP_MassEditTool_Step_Pick_Field', /^GameEditionDisable/)
  const set = { field: 'GameEditionDisable', operator: 'Set', value: '', value2: '' }
  await vi.waitFor(() => expect(sent('map/mass-edit/plan').at(-1)).toMatchObject({ steps: [set] }))
})

test('objects are deleted after a question, unless the inputs are others', async () => {
  const { button, choose, page, sent, textbox } = await setup(MassEdit)
  await button('MAP_MassEditTool_Find').click()
  await expect.element(page.getByText('3 objects')).toBeVisible()
  await textbox('MAP_SearchTool_Name').fill('100')
  await userEvent.keyboard('{Tab}')
  await expect.element(page.getByText('MAP_MassEditTool_Matches_Stale')).toBeVisible()
  await page.getByRole('tab', { name: editTab }).click()
  await choose('MAP_MassEditTool_Action_Header', 'MAP_MassEditTool_Action_Delete')
  await expect.element(button('MAP_MassEditTool_Delete')).toBeDisabled()

  await page.getByRole('tab', { name: 'MAP_MassEditTool_Tab_Find' }).click()
  await button('MAP_MassEditTool_Find').click()
  await expect.element(page.getByText('MAP_MassEditTool_Matches_Stale')).not.toBeInTheDocument()
  await page.getByRole('tab', { name: editTab }).click()
  await button('MAP_MassEditTool_Delete').click()
  await expect.element(dialog.getByText('Delete 3 objects?')).toBeVisible()
  expect(sent('map/mass-edit/delete')).toEqual([])
  await dialog.getByRole('button', { name: 'MAP_MassEditTool_Delete', exact: true }).click()
  await expect.element(page.getByText('Deleted 2 objects.')).toBeVisible()
  expect(sent('map/mass-edit/delete')).toMatchObject([{ unloaded: [] }])
})

test('deletion sends the same unloaded maps that were named in the warning', async () => {
  const { button, choose, page, sent } = await setup(MassEdit)
  await choose('MAP_MassEditTool_Scope', 'MAP_MassEditTool_Scope_All_Maps')
  await button('MAP_MassEditTool_Find').click()
  await expect.element(page.getByText('3 objects in 2 maps')).toBeVisible()
  await page.getByRole('tab', { name: editTab }).click()
  await choose('MAP_MassEditTool_Action_Header', 'MAP_MassEditTool_Action_Delete')
  await button('MAP_MassEditTool_Delete').click()
  await expect.element(dialog.getByText(/m11_00_00_00/)).toBeVisible()
  expect(sent('map/mass-edit/delete')).toEqual([])
  await dialog.getByRole('button', { name: 'MAP_MassEditTool_Delete', exact: true }).click()
  await expect.element(page.getByText('Deleted 2 objects.')).toBeVisible()
  expect(sent('map/mass-edit/delete')).toMatchObject([{ unloaded: ['m11_00_00_00'] }])
})
