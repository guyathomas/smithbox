import { expect, test, vi } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import type { Component } from 'svelte'
import { ApiError } from '$lib/api'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import type { ModelViewState } from '../../../bindings/ed-model/model_edits'
import type {
  ModelEditableField,
  ModelMassEditQuery,
  ModelMassEditState,
  ModelSearchState,
} from '../../../bindings/ed-model/search_massedit'
import Panel from '../Panel.test.svelte'
import { sharedOf } from '../ui/shared.svelte'
import MassEdit from './MassEdit.svelte'
import SearchTool from './SearchTool.svelte'
import { MassEditForm, newCondition, SearchForm } from './state.svelte'

setTexts({
  MODEL_SearchTool_Results: '{0} results',
  MODEL_MassEditTool_Matches: '{0} objects in {1} models',
  MODEL_MassEditTool_Field_Count: '({0} have it)',
  MODEL_MassEditTool_Changes_Summary: '{0} changes to {1} objects in {2} models.',
  MODEL_MassEditTool_Changes_Skipped: '{0} objects are skipped:',
  MODEL_MassEditTool_Applied: 'Applied to {0} objects.',
  MODEL_MassEditTool_Applied_Save_All: '{0} models are unsaved.',
  MODEL_MassEditTool_Deleted: 'Deleted {0} objects.',
  MODEL_MassEditTool_Delete_Confirm_Text: 'Delete {0} objects?',
})

const shown: ModelViewState = {
  view: 0,
  model: { model: 9, container: 1, name: 'c1000', unsaved: false } as unknown as ModelViewState['model'],
  loading: null,
  selection: [],
  selectedName: null,
  rootSelected: false,
  canPull: false,
  parked: [],
  version: 1,
  docs: [9],
}
const field = (path: string, more: Partial<ModelEditableField>): ModelEditableField => ({
  path,
  type: 'Single',
  kind: 'Number',
  count: 3,
  operators: ['Set', 'Add'],
  options: [],
  ...more,
})
const fields = [
  field('Flags', { type: 'NodeFlags', kind: 'Enum', count: 1, operators: ['Set'], options: ['Disabled', 'Bone'] }),
  field('FollowAttachBone', { type: 'Boolean', kind: 'Bool', operators: ['Set', 'Toggle'] }),
  field('Name', { type: 'String', kind: 'Text', operators: ['Set', 'Replace'] }),
  field('Position', { type: 'Vector3', kind: 'Vector' }),
]

// What a view has is kept outside of its tools, so that each test has a project of its own
let project = 1700
async function setup(of: Component<Record<string, never>>, more: MockHandlers = {}) {
  await screen.viewport(900, 750)
  const lists = fakeLists({
    'model/search': [{ id: 11, cells: ['Dummy 100  ReferenceID = 100', ''] }],
    'model/mass-edit/matches': [{ id: 21, cells: ['Dummy 100', ''] }],
    'model/mass-edit/changes': [{ id: 31, cells: ['Dummy 100  ReferenceID: 100 → 101', ''] }],
  })
  let id = 1
  let search: ModelSearchState | null = null
  let state: ModelMassEditState = { found: null, plan: null, applied: null }
  const found = (query: ModelMassEditQuery) => ({
    id: id++,
    query,
    matches: 3,
    models: 2,
    unloaded: true,
    stale: false,
    fields,
  })
  const mock = mockBackend({
    ...lists.handlers,
    'model/view/state': () => shown,
    'model/view/file': () => ({ file: null, models: null, error: null, asked: null, hasAssets: true }),
    'settings/get': () => ({}),
    'model/search/state': () => search,
    'model/search/shown': () => 1,
    'model/search/clear': () => (search = null),
    'model/search/run': ({ query, scope, list }) =>
      (search = { run: id++, query, scope, list, listed: 3, more: false, cancelled: false }),
    'model/mass-edit/state': () => state,
    'model/mass-edit/shown': () => 1,
    'model/mass-edit/clear': () => {
      state = { found: null, plan: null, applied: null }
      return null
    },
    'model/mass-edit/find': ({ query }) => (state = { found: found(query), plan: null, applied: null }),
    'model/mass-edit/plan': ({ steps }) => {
      const skips = [{ reason: 'Has no field', count: 1 }]
      const plan = { id: id++, steps, changes: 2, objects: 2, models: 1, unchanged: 0, skips }
      return (state = { ...state, plan })
    },
    'model/mass-edit/apply': () => {
      const applied = { action: 'Edit', count: 2, stale: 0, skipped: 0, reasons: [], unloaded: 1 } as const
      return (state = { ...state, plan: null, applied: { ...applied, reasons: [] } })
    },
    'model/mass-edit/delete': () => {
      const applied = { action: 'Delete', count: 2, stale: 0, skipped: 1, unloaded: 0 } as const
      return (state = { ...state, plan: null, applied: { ...applied, reasons: ['Not loaded'] } })
    },
    ...more,
  })
  const own = ++project
  const page = await render(Panel, { of, project: own })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  const button = (name: string) => page.getByRole('button', { name, exact: true })
  const textbox = (name: string) => page.getByRole('textbox', { name, exact: true })
  const choose = async (combo: string, option: string) => {
    await page.getByRole('combobox', { name: new RegExp(`^${combo}`) }).click()
    await screen.getByRole('option', { name: option, exact: true }).click()
  }
  return { mock, page, sent, button, textbox, choose, project: own }
}

const objectBox = 'MODEL_SearchTool_Object'
const editTab = 'MODEL_MassEditTool_Tab_Edit'

test('leaving a field with another text starts one search', async () => {
  const { page, sent, button, textbox, project } = await setup(SearchTool)
  await expect.element(button('MODEL_SearchTool_Search')).toBeDisabled()
  // The one model needs no name
  await expect.element(textbox('MODEL_SearchTool_Model')).not.toBeInTheDocument()
  await textbox(objectBox).fill('dummy')
  await userEvent.keyboard('{Enter}')
  await expect.element(page.getByText('3 results')).toBeVisible()
  const query = { model: '', object: 'dummy', field: newCondition(), exact: false }
  expect(sent('model/search/run')).toEqual([{ view: 0, mode: 'Local', scope: 'CurrentModel', list: null, query }])

  // What a click selects is shown in the contents
  await page.getByRole('option', { name: 'Dummy 100  ReferenceID = 100' }).click()
  await vi.waitFor(() => expect(sharedOf(project).wanted[0]).toBe(true))
  expect(sent('list/select')).toHaveLength(1)
})

test('a view without a model can only search all', async () => {
  const { page, sent, choose, textbox } = await setup(SearchTool, {
    'model/view/state': () => ({ ...shown, model: null }),
  })
  await expect.element(page.getByText('MODEL_SearchTool_No_Model')).toBeVisible()
  await page.getByRole('tab', { name: 'EDITOR_Search_Tab_Global' }).click()
  await choose('MODEL_SearchTool_Lists', 'MODEL_ENUM_ModelListType_Parts')
  await textbox('MODEL_SearchTool_Model').fill('am_m')
  await userEvent.keyboard('{Tab}')
  await vi.waitFor(() =>
    expect(sent('model/search/run')).toMatchObject([{ mode: 'Global', list: 'parts', query: { model: 'am_m' } }]),
  )
  await expect.element(page.getByText('3 results')).toBeVisible()
  // Models can't be edited, only what is in them
  await expect.element(page.getByText('MODEL_SearchTool_Send_To_Mass_Edit')).not.toBeInTheDocument()
  await page.getByRole('button', { name: 'MODEL_SearchTool_Clear' }).click()
  await expect.element(textbox('MODEL_SearchTool_Model')).toHaveValue('')
  await expect.element(page.getByText('3 results')).not.toBeInTheDocument()
})

test('why a search failed', async () => {
  const refuse = () => {
    throw new ApiError({ code: 'Refused', message: 'It is broken', details: null })
  }
  const { page, textbox } = await setup(SearchTool, { 'model/search/run': refuse })
  await textbox(objectBox).fill('mesh')
  await userEvent.keyboard('{Enter}')
  await expect.element(page.getByText('It is broken')).toBeVisible()
})

test('sending a search to Mass Edit finds the same', async () => {
  const { button, page, sent, textbox } = await setup(SearchTool)
  await textbox('MODEL_SearchTool_Value').fill('100')
  await userEvent.keyboard('{Enter}')
  await expect.element(page.getByText('3 results')).toBeVisible()
  await button('MODEL_SearchTool_Send_To_Mass_Edit').click()
  const conditions = [{ ...newCondition(), value: '100' }]
  await vi.waitFor(() =>
    expect(sent('model/mass-edit/find')).toMatchObject([{ view: 0, query: { scope: 'CurrentModel', conditions } }]),
  )
})

test('the inputs of a search', () => {
  const form = new SearchForm('Local')
  form.model = 'c1000'
  expect(form.hasQuery).toBe(false)
  form.scope = 'CurrentFile'
  expect(form.query.model).toBe('c1000')
  form.clear()
  form.field.comparison = 'Between'
  form.field.value2 = '5'
  expect(form.hasQuery).toBe(true)
})

test('what a search was for becomes the inputs of Mass Edit', () => {
  const form = new MassEditForm()
  const query = { model: 'c1000', object: 'Bone', field: { ...newCondition(), value: '5' }, exact: true }
  const state = { run: 1, query, list: null, listed: 1, more: false, cancelled: false }
  form.load({ ...state, scope: 'CurrentModel' })
  // The whole text of a value
  const conditions = [{ ...newCondition(), comparison: 'Equals', value: '5' }]
  expect(form.query).toEqual({
    scope: 'CurrentModel',
    list: null,
    model: '',
    kind: null,
    object: 'Bone',
    conditions,
    exact: true,
  })
  form.load({ ...state, scope: 'AllModels', list: 'parts' })
  expect(form.query).toMatchObject({ model: 'c1000', list: 'parts' })
})

test('changing the objects that were found', async () => {
  const { button, choose, page, sent, textbox } = await setup(MassEdit)
  await button('MODEL_MassEditTool_Find').click()
  await expect.element(page.getByText('3 objects in 2 models')).toBeVisible()
  await page.getByRole('tab', { name: editTab }).click()
  await expect.element(page.getByText('MODEL_MassEditTool_Changes_No_Steps')).toBeVisible()
  await expect.element(page.getByText('MODEL_MassEditTool_Unloaded_Warning')).toBeVisible()
  await choose('MODEL_MassEditTool_Step_Pick_Field', 'Position')
  await choose('MODEL_MassEditTool_Step_Operator', '+')
  await textbox('MODEL_MassEditTool_Value_Vector_Hint').fill('1')
  await userEvent.keyboard('{Tab}')
  await expect.element(page.getByText('2 changes to 2 objects in 1 models.')).toBeVisible()
  const step = { field: 'Position', operator: 'Add', value: '1', value2: '' }
  await vi.waitFor(() => expect(sent('model/mass-edit/plan').at(-1)).toEqual({ view: 0, steps: [step] }))
  await expect.element(page.getByText('Has no field (1)')).toBeVisible()
  await button('MODEL_MassEditTool_Apply').click()
  await expect.element(page.getByText('Applied to 2 objects.')).toBeVisible()
  await expect.element(page.getByText('1 models are unsaved.')).toBeVisible()
  expect(sent('model/mass-edit/apply')).toHaveLength(1)
})

test('each kind of field has its own values', async () => {
  const { button, choose, page, sent, textbox } = await setup(MassEdit)
  await button('MODEL_MassEditTool_Find').click()
  await expect.element(page.getByText('3 objects in 2 models')).toBeVisible()
  await page.getByRole('tab', { name: editTab }).click()
  await choose('MODEL_MassEditTool_Step_Pick_Field', 'Flags (1 have it)')
  await choose('MODEL_MassEditTool_Step_Pick_Value', 'Bone')
  await vi.waitFor(() => expect(sent('model/mass-edit/plan').at(-1)).toMatchObject({ steps: [{ value: 'Bone' }] }))
  await choose('MODEL_MassEditTool_Step_Pick_Field', 'Name')
  await choose('MODEL_MassEditTool_Step_Operator', 'MODEL_MassEditTool_Operator_Replace')
  await textbox('MODEL_MassEditTool_Replace_Find_Hint').fill('L_')
  await textbox('MODEL_MassEditTool_Replace_With_Hint').fill('R_')
  await userEvent.keyboard('{Tab}')
  const replace = { field: 'Name', operator: 'Replace', value: 'L_', value2: 'R_' }
  await vi.waitFor(() => expect(sent('model/mass-edit/plan').at(-1)).toMatchObject({ steps: [replace] }))
  // What another kind can't do is set again
  await choose('MODEL_MassEditTool_Step_Pick_Field', 'FollowAttachBone')
  const set = { field: 'FollowAttachBone', operator: 'Set', value: '', value2: '' }
  await vi.waitFor(() => expect(sent('model/mass-edit/plan').at(-1)).toMatchObject({ steps: [set] }))
})

test('objects are deleted after a question, unless the inputs are others', async () => {
  const { button, choose, page, sent, textbox } = await setup(MassEdit)
  await button('MODEL_MassEditTool_Find').click()
  await expect.element(page.getByText('3 objects in 2 models')).toBeVisible()
  await textbox('MODEL_MassEditTool_Object_Name_Hint').fill('100')
  await userEvent.keyboard('{Tab}')
  await expect.element(page.getByText('MODEL_MassEditTool_Matches_Stale')).toBeVisible()
  await page.getByRole('tab', { name: editTab }).click()
  await choose('MODEL_MassEditTool_Action_Header', 'MODEL_MassEditTool_Action_Delete')
  await expect.element(button('MODEL_MassEditTool_Delete')).toBeDisabled()

  await page.getByRole('tab', { name: 'MODEL_MassEditTool_Tab_Find' }).click()
  await button('MODEL_MassEditTool_Find').click()
  await expect.element(page.getByText('MODEL_MassEditTool_Matches_Stale')).not.toBeInTheDocument()
  await page.getByRole('tab', { name: editTab }).click()
  await button('MODEL_MassEditTool_Delete').click()
  const dialog = screen.getByRole('alertdialog').or(screen.getByRole('dialog'))
  await expect.element(dialog.getByText('Delete 3 objects?')).toBeVisible()
  expect(sent('model/mass-edit/delete')).toEqual([])
  await dialog.getByRole('button', { name: 'MODEL_MassEditTool_Delete', exact: true }).click()
  await expect.element(page.getByText('Deleted 2 objects.')).toBeVisible()
  await expect.element(page.getByText('Not loaded')).toBeVisible()
})
