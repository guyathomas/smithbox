import { beforeEach, expect, test, vi } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { ApiError } from '$lib/api'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import type {
  GparamMassEditFound,
  GparamMassEditQuery,
  GparamMassEditState,
  GparamPlanned,
  GparamSearchState,
} from '../../../bindings/ed-gparam/search_massedit'
import type { GparamPanel } from '../../../bindings/ed-gparam/ui'
import { formsOf, MassEditForm, newCondition, scopesOf } from './state.svelte'
import { targetMenu } from './targets'
import Tool from './Tool.test.svelte'

setTexts({
  GPARAM_SearchTool_Results: '{0} results.',
  GPARAM_SearchTool_Results_Truncated: 'The first {0} results.',
  GPARAM_SearchTool_Results_Filtered: '({0} shown)',
  GPARAM_MassEditTool_Matches_Values: '{0} values in {1} fields.',
  GPARAM_MassEditTool_Matches_Groups: '{0} groups.',
  GPARAM_MassEditTool_Matches_Files: 'In {0} files.',
  GPARAM_MassEditTool_Changes_Summary: '{0} changes to {1} values of {2} fields.',
  GPARAM_MassEditTool_Changes_Skipped: '{0} left out.',
  GPARAM_MassEditTool_Applied: 'Changed {0}.',
  GPARAM_MassEditTool_Applied_Save_All: 'Use {0}.',
  GPARAM_MassEditTool_Deleted_Groups: 'Deleted {0} groups.',
  GPARAM_MassEditTool_Delete_Confirm_Groups: 'Delete {0} groups?',
})

let view = 100
// What a view has is kept outside of its tools
beforeEach(() => void view++)

const none = { text: '', exact: false }
const panel: GparamPanel = {
  file: { row: 21, name: 'm10', path: '/param/m10.gparam', isInProject: true, isInGame: true },
  doc: 7,
  error: null,
  group: { id: 31, key: 'fog', name: 'Fog', count: 2 },
  field: { id: 41, key: 'color', name: 'Color', count: 2 },
  rows: [51],
  active: 51,
  hasTimeOfDay: true,
  searches: { files: none, groups: none, fields: none, values: none },
  duplicateOffset: 5,
  hasBinders: false,
  docs: [7],
  version: 1,
}

type Which = 'search' | 'mass-edit'
async function setup(which: Which, change: Partial<GparamPanel> = {}, more: MockHandlers = {}) {
  const lists = fakeLists({
    'gparam/search': [{ id: 11, cells: ['fog  color  5'] }],
    'gparam/mass-edit/matches': [{ id: 21, cells: ['fog  color  5  1.5'] }],
    'gparam/mass-edit/changes': [{ id: 31, cells: ['fog  color  5: 1.5 -> 2'] }],
  })
  let id = 1
  let search: GparamSearchState | null = null
  let state: GparamMassEditState = { found: null, plan: null, applied: null }
  const found = (query: GparamMassEditQuery): GparamMassEditFound => ({
    id: id++,
    query,
    matches: 3,
    fields: 2,
    files: 1,
    stale: false,
    choices: null,
  })
  const mock = mockBackend({
    ...lists.handlers,
    'gparam/view': () => ({ ...panel, ...change }),
    'settings/get': () => ({}),
    'gparam/search/state': () => search,
    'gparam/search/shown': () => 1,
    'gparam/search/clear': () => (search = null),
    'gparam/search/run': ({ query, scope }) =>
      (search = { run: id++, query, scope, level: 'Value', listed: 3, more: false, cancelled: false }),
    'gparam/mass-edit/state': () => state,
    'gparam/mass-edit/shown': () => 1,
    'gparam/mass-edit/clear': () => {
      state = { found: null, plan: null, applied: null }
      return null
    },
    'gparam/mass-edit/find': ({ query }) => (state = { found: found(query), plan: null, applied: null }),
    'gparam/mass-edit/plan': ({ edit }) => {
      const skips = [{ reason: 'No time', count: 1 }]
      const counts = { changes: 2, values: 2, fields: 1, unchanged: 0, moved: 0, skips }
      const plan: GparamPlanned = { id: id++, edit, problem: null, ...counts }
      return (state = { ...state, plan })
    },
    'gparam/mass-edit/apply': () => {
      const applied = { action: 'Edit', count: 2, stale: 0 } as const
      return (state = { found: { ...state.found!, stale: true }, plan: null, applied })
    },
    'gparam/mass-edit/delete': () => {
      const applied = { action: 'Delete', count: 3, stale: 0 } as const
      return (state = { found: { ...state.found!, stale: true }, plan: null, applied })
    },
    ...more,
  })
  const page = await render(Tool, { which, view })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  const button = (name: string) => page.getByRole('button', { name, exact: true })
  const textbox = (name: string) => page.getByRole('textbox', { name, exact: true })
  const choose = async (combo: string, option: string) => {
    await page.getByRole('combobox', { name: new RegExp(`^${combo}: `) }).click()
    await screen.getByRole('option', { name: option, exact: true }).click()
  }
  return { mock, page, sent, button, textbox, choose }
}

const find = 'GPARAM_MassEditTool_Find'
const editTab = 'GPARAM_MassEditTool_Tab_Edit'

test('leaving a field with another text starts one search', async () => {
  const { page, sent, button, textbox } = await setup('search')
  await expect.element(button('GPARAM_SearchTool_Search')).toBeDisabled()
  await textbox('GPARAM_SearchTool_Group').fill('fog')
  await userEvent.keyboard('{Enter}')
  await expect.element(page.getByText('3 results.')).toBeVisible()
  const query = { file: '', group: 'fog', field: '', value: newCondition(), exact: false }
  expect(sent('gparam/search/run')).toEqual([{ view, mode: 'Local', scope: 'SelectedFile', query }])
  await expect.element(page.getByRole('option', { name: 'fog  color  5' })).toBeVisible()
})

test('a search in what is selected needs a selection', async () => {
  const { page, sent, choose, textbox } = await setup('search', { group: null, field: null, rows: [] })
  await textbox('GPARAM_SearchTool_Group').fill('fog')
  await choose('GPARAM_SearchTool_Scope', 'GPARAM_SearchTool_Scope_Group')
  await expect.element(page.getByText('GPARAM_SearchTool_No_Group')).toBeVisible()
  await expect.element(page.getByRole('button', { name: 'GPARAM_SearchTool_Search' })).toBeDisabled()
  // It was left before the scope was another
  expect(sent('gparam/search/run')).toHaveLength(1)
})

test('all files have a search of their own', async () => {
  const { page, sent, textbox } = await setup('search', { file: null, group: null, field: null })
  await page.getByRole('tab', { name: 'EDITOR_Search_Tab_Global' }).click()
  await textbox('GPARAM_SearchTool_File').fill('m10')
  await userEvent.keyboard('{Tab}')
  await vi.waitFor(() => expect(sent('gparam/search/run')).toMatchObject([{ mode: 'Global', query: { file: 'm10' } }]))
  await page.getByRole('button', { name: 'GPARAM_SearchTool_Clear' }).click()
  await expect.element(textbox('GPARAM_SearchTool_File')).toHaveValue('')
  await expect.element(page.getByText('3 results.')).not.toBeInTheDocument()
})

test('why a search failed', async () => {
  const refuse = () => {
    throw new ApiError({ code: 'Refused', message: 'It is broken', details: null })
  }
  const { page, textbox } = await setup('search', {}, { 'gparam/search/run': refuse })
  await textbox('GPARAM_SearchTool_Field').fill('color')
  await userEvent.keyboard('{Enter}')
  await expect.element(page.getByText('It is broken')).toBeVisible()
})

test('sending a search to Mass Edit finds the same', async () => {
  const { button, page, sent, textbox } = await setup('search')
  await textbox('GPARAM_SearchTool_Value').fill('1.5')
  await userEvent.keyboard('{Enter}')
  await expect.element(page.getByText('3 results.')).toBeVisible()
  await button('GPARAM_SearchTool_Send_To_Mass_Edit').click()
  const conditions = [{ ...newCondition(), value: '1.5' }]
  await vi.waitFor(() =>
    expect(sent('gparam/mass-edit/find')).toMatchObject([
      { view, query: { target: 'Values', scope: 'SelectedFile', conditions } },
    ]),
  )
})

test('what a search was for becomes the inputs of Mass Edit', () => {
  const form = new MassEditForm()
  const query = { file: 'm10', group: 'fog', field: '', value: newCondition(), exact: true }
  form.load(query, 'Group', 'SelectedGroup')
  expect(form.query).toMatchObject({ target: 'Groups', scope: 'SelectedFile', file: '', group: 'fog', conditions: [] })
  form.load({ ...query, field: 'color', value: { ...newCondition(), value: '5' } }, 'Value', 'AllFiles')
  expect(form.query).toMatchObject({ target: 'Values', scope: 'AllFiles', file: 'm10', field: 'color' })
  // The whole text of a value
  expect(form.query.conditions).toEqual([{ ...newCondition(), comparison: 'Equals', value: '5' }])
})

test('a target has the scopes that it can be in', () => {
  expect(scopesOf('Groups')).toEqual(['SelectedFile', 'AllFiles'])
  expect(scopesOf('Fields')).toEqual(['SelectedGroup', 'SelectedFile', 'AllFiles'])
  const form = new MassEditForm()
  form.scope = 'SelectedValues'
  form.group = 'fog'
  // The scope says it already
  expect(form.query.group).toBe('')
  form.setTarget('Fields')
  expect(form.scope).toBe('SelectedGroup')
})

test('changing the values that were found', async () => {
  const { button, choose, page, sent, textbox } = await setup('mass-edit')
  await choose('GPARAM_MassEditTool_Scope_Header', 'GPARAM_MassEditTool_Scope_All_Files')
  await button(find).click()
  await expect.element(page.getByText('3 values in 2 fields. In 1 files.')).toBeVisible()
  await page.getByRole('tab', { name: editTab }).click()
  await expect.element(page.getByText('GPARAM_MassEditTool_Changes_No_Steps')).toBeVisible()
  await choose('GPARAM_MassEditTool_Step_Pick_Field', 'GPARAM_MassEditTool_Field_Value')
  await textbox('GPARAM_MassEditTool_Step_Value_Hint').fill('2')
  await userEvent.keyboard('{Tab}')
  await expect.element(page.getByText('2 changes to 2 values of 1 fields.')).toBeVisible()
  await vi.waitFor(() =>
    expect(sent('gparam/mass-edit/plan').at(-1)).toEqual({
      view,
      edit: { kind: 'Edit', steps: [{ field: 'Value', operator: 'Set', value: '2' }] },
    }),
  )
  await expect.element(page.getByText('1 left out.')).toBeVisible()
  await button('GPARAM_MassEditTool_Apply').click()
  await expect.element(page.getByText('Changed 2.')).toBeVisible()
  await expect.element(page.getByText('Use EDITOR_Menubar_Action_SaveAll.')).toBeVisible()
  expect(sent('gparam/mass-edit/apply')).toHaveLength(1)
})

test('other inputs need another search', async () => {
  const { button, page, textbox } = await setup('mass-edit')
  await button(find).click()
  await expect.element(page.getByText('3 values in 2 fields.')).toBeVisible()
  await expect.element(page.getByText('GPARAM_MassEditTool_Matches_Stale')).not.toBeInTheDocument()
  await textbox('GPARAM_MassEditTool_Group').fill('fog')
  await userEvent.keyboard('{Tab}')
  await expect.element(page.getByText('GPARAM_MassEditTool_Matches_Stale')).toBeVisible()
  await page.getByRole('tab', { name: editTab }).click()
  await chooseDelete(page)
  await expect.element(button('GPARAM_MassEditTool_Delete')).toBeDisabled()
})

async function chooseDelete(page: Awaited<ReturnType<typeof setup>>['page']) {
  await page.getByRole('combobox', { name: /^GPARAM_MassEditTool_Action_Header: / }).click()
  await screen.getByRole('option', { name: 'GPARAM_MassEditTool_Action_Delete', exact: true }).click()
}

test('groups are deleted after a question', async () => {
  const { button, choose, page, sent } = await setup('mass-edit')
  await choose('GPARAM_MassEditTool_Target_Header', 'GPARAM_MassEditTool_Target_Groups')
  await button(find).click()
  await expect.element(page.getByText('3 groups.')).toBeVisible()
  await page.getByRole('tab', { name: editTab }).click()
  await button('GPARAM_MassEditTool_Delete').click()
  const dialog = screen.getByRole('alertdialog').or(screen.getByRole('dialog'))
  await expect.element(dialog.getByText('Delete 3 groups?')).toBeVisible()
  expect(sent('gparam/mass-edit/delete')).toEqual([])
  await dialog.getByRole('button', { name: 'GPARAM_MassEditTool_Delete', exact: true }).click()
  await expect.element(page.getByText('Deleted 3 groups.')).toBeVisible()
})

test('the menu of a list fills a search', () => {
  const row = { id: 51, cells: ['Row 0', '5', '12', '1.5'] }
  const items = targetMenu('Value', 1, view, row as never, panel)
  const target = items[1]
  if (!target || typeof target === 'string' || !('items' in target)) throw new Error('no menu')
  const [, inAll] = target.items as { onselect: () => void }[]
  inAll?.onselect()
  const forms = formsOf(1, view)
  expect(forms.mode).toBe('Global')
  expect(forms.searches.Global.query).toEqual({
    file: '',
    group: 'fog',
    field: 'color',
    value: { part: 'ID', comparison: 'Equals', value: '5', value2: '' },
    exact: false,
  })
})
