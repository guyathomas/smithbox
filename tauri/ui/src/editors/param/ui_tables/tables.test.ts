import { expect, test, vi } from 'vitest'
import { userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { ApiError } from '$lib/api'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import { panels, shortcuts, type Context } from '$lib/shell/define'
import type { TablePanel } from '../../../bindings/ed-param/ui_tables'
import Panel from './Panel.test.svelte'
import './panels'

setTexts({
  PARAM_TableWindow_Search_Match_Count: '{0} / {1} groups',
  PARAM_TableWindow_Edit_Title: 'Edit {0}',
  PARAM_TableWindow_Not_Table_Hint: '{0} has none',
})

const panel: TablePanel = {
  param: 7,
  paramName: 'ItemTableParam',
  state: 'Shown',
  group: 11,
  search: '',
  searchError: null,
  found: '2',
  total: '1,234',
  hasWeights: true,
  version: 1,
  docs: [7],
}

async function setup(change: Partial<TablePanel> = {}, more: MockHandlers = {}) {
  const lists = fakeLists({
    'param/tables': [
      { id: 11, cells: ['100', 'Swords', '', '4', '40'] },
      { id: 12, cells: ['101', '', 'Pellet', '2', '0'] },
    ],
  })
  lists.selected.add(11)
  lists.active = 11
  const settings: Record<string, unknown> = {
    ParamEditor_Display_Table_List: true,
    ParamEditor_Table_List_Display_Group_Stats: true,
    ParamEditor_Table_List_Search_Rows: false,
    Param_Toolbar_Duplicate_Offset: 1,
    Param_Toolbar_Duplicate_Amount: 1,
  }
  const mock = mockBackend({
    ...lists.handlers,
    'param/table/panel': () => ({ ...panel, ...change }),
    'param/table/search': () => null,
    'param/table/rename': () => null,
    'param/table/set-id': () => null,
    'param/table/add': () => null,
    'param/table/duplicate': () => null,
    'param/table/delete': () => null,
    'param/table/free-id': () => '102',
    'param/table/check-id': ({ id }) => (id === '101' ? 'used' : null),
    'settings/get': () => settings,
    'settings/set': ({ values }) => {
      Object.assign(settings, values)
      mock.emit({ kind: 'settings-changed', keys: Object.keys(values) })
      return null
    },
    ...more,
  })
  const page = await render(Panel)
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  return {
    mock,
    page,
    sent,
    settings,
    lists,
    row: (name: string) => page.getByRole('option', { name: new RegExp(name) }),
  }
}

test('the groups stand between the params and the rows', () => {
  const left = [...panels].filter(([, panel]) => panel.dock === 'left').map(([id]) => id)
  expect(left).toEqual(['param/params', 'param/tables', 'param/rows'])
})

test('a group without a name shows that of a row, and one without a weight is marked', async () => {
  const { page, row, settings } = await setup()
  await expect.element(page.getByRole('status')).toHaveTextContent('2 / 1,234 groups')
  await expect.element(row('Pellet').getByText('Pellet')).toHaveClass('muted')
  await expect.element(row('Swords').getByText('Swords')).not.toHaveClass('muted')
  await expect.element(row('Pellet').getByText('0', { exact: true })).toHaveClass('zero')

  await page.getByRole('button', { name: 'PARAM_TableWindow_Stats' }).click()
  await expect.element(row('Swords').getByText('40')).not.toBeInTheDocument()
  expect(settings).toMatchObject({ ParamEditor_Table_List_Display_Group_Stats: false })
})

test('without a weight in the param there is no column for it', async () => {
  const { page, row } = await setup({ hasWeights: false })
  await expect.element(row('Swords').getByText('4', { exact: true })).toBeVisible()
  await expect.element(page.getByText('PARAM_TableWindow_Col_Weight')).not.toBeInTheDocument()
})

test('other params say why there are no groups', async () => {
  const { page } = await setup({ state: 'None', paramName: 'NpcParam' })
  await expect.element(page.getByText('NpcParam has none')).toBeVisible()
})

test('the groups can be hidden, and shown again', async () => {
  const { page, mock, settings } = await setup()
  mock.use({
    'param/table/panel': () => ({ ...panel, state: settings.ParamEditor_Display_Table_List ? 'Shown' : 'Hidden' }),
  })
  await page.getByRole('button', { name: 'PARAM_ParamWindow_Display_Table_View' }).click()
  await expect.element(page.getByText('PARAM_TableWindow_Hidden_Hint')).toBeVisible()
  await page.getByRole('button', { name: 'PARAM_ParamWindow_Display_Table_View' }).click()
  await expect.element(page.getByRole('listbox')).toBeVisible()
})

test('a search that fails says why, and what is searched can be changed', async () => {
  const { page, row, sent, settings } = await setup({ search: 'id (', searchError: 'missing )' })
  await expect.element(page.getByRole('alert')).toHaveTextContent('PARAM_SE_Error_Search_Header missing )')
  await expect.element(row('Pellet')).toBeVisible()
  expect(sent('list/open')).toEqual([{ source: 'param/tables', args: { view: 0, param: 7, search: 'id (' } }])
  await page.getByRole('button', { name: 'PARAM_TableWindow_ToggleSearchRows_Rows' }).click()
  await expect.element(page.getByPlaceholder('PARAM_TableWindow_Search_Rows_Hint')).toBeVisible()
  expect(settings).toMatchObject({ ParamEditor_Table_List_Search_Rows: true })
  await page.getByRole('search').getByRole('textbox').fill('name x')
  await vi.waitFor(() => expect(sent('param/table/search')).toEqual([{ view: 0, text: 'name x' }]))
})

test('the list has a search before the panel does, so that a key is for what it finds', async () => {
  const { page, row, sent } = await setup()
  await expect.element(row('Swords')).toBeVisible()
  await page.getByRole('search').getByRole('textbox').fill('pel')
  // The panel still answers without a search
  await vi.waitFor(() =>
    expect(sent('list/refresh').at(-1)).toMatchObject({ args: { view: 0, param: 7, search: 'pel' } }),
  )
})

/** The first rename makes the document, so nobody could know of it before. */
test('names from a document that is new are shown', async () => {
  const { mock, row, lists } = await setup()
  await expect.element(row('Swords')).toBeVisible()
  lists.rows['param/tables']![0]!.cells[1] = 'Blades'
  const cause = { kind: 'Edit', history: { editor: 'param', view: 0 } } as const
  mock.emit({ kind: 'doc-changed', project: 1, cause, version: 9, docs: [99], ids: 'All' })
  await expect.element(row('Blades')).toBeVisible()
})

test('Alt+click renames a group, beginning with the name that is shown', async () => {
  const { page, row, sent } = await setup()
  await row('Pellet')
    .getByText('Pellet')
    .click({ modifiers: ['Alt'] })
  const field = page.getByRole('textbox', { name: 'PARAM_TableWindow_Col_Name' })
  await expect.element(field).toHaveFocus()
  await expect.element(field).toHaveValue('Pellet')
  // Left as it was, the group stays without a name
  await userEvent.keyboard('{Enter}')
  await expect.element(field).not.toBeInTheDocument()

  await row('Pellet')
    .getByText('Pellet')
    .click({ modifiers: ['Alt'] })
  await field.fill('Stones')
  await userEvent.keyboard('{Escape}')
  await expect.element(field).not.toBeInTheDocument()
  expect(sent('param/table/rename')).toEqual([])

  await row('Pellet')
    .getByText('Pellet')
    .click({ modifiers: ['Alt'] })
  await field.fill('Stones')
  await userEvent.keyboard('{Enter}')
  await vi.waitFor(() => expect(sent('param/table/rename')).toEqual([{ group: 12, name: 'Stones' }]))
  await expect.element(page.getByRole('listbox')).toHaveFocus()
})

test('the ID and the name of a group are set only by Apply, and only what was changed', async () => {
  const { page, row, sent, lists } = await setup()
  await row('Swords').click({ button: 'right' })
  await page.getByText('PARAM_TableWindow_Edit', { exact: true }).click()
  const dialog = page.getByRole('dialog', { name: 'Edit 100' })
  const [id, name] = [dialog.getByRole('textbox').first(), dialog.getByRole('textbox').nth(1)]
  await expect.element(id).toHaveValue('100')
  await expect.element(name).toHaveValue('Swords')
  const apply = dialog.getByRole('button', { name: 'KIT_Apply' })
  await id.fill('101')
  await userEvent.keyboard('{Tab}')
  await expect.element(dialog.getByRole('alert')).toHaveTextContent('used')
  await expect.element(apply).toHaveAttribute('aria-disabled', 'true')
  await id.fill('0100')
  await userEvent.keyboard('{Tab}')
  await expect.element(dialog.getByRole('alert')).not.toBeInTheDocument()
  // Whether that is its own is for Rust to say
  expect(sent('param/table/check-id')).toEqual(['101', '0100'].map((id) => ({ param: 7, id, group: 11 })))
  await id.fill('102')
  await userEvent.keyboard('{Tab}')
  expect(sent('param/table/set-id')).toEqual([])
  // Whatever is chosen meanwhile
  lists.active = 12
  await apply.click()
  await vi.waitFor(() => expect(sent('param/table/set-id')).toEqual([{ view: 0, group: 11, id: '102' }]))
  await expect.element(dialog).not.toBeInTheDocument()
  expect(sent('param/table/rename')).toEqual([])
})

test('a new group begins with the next free ID, and a refusal stays in the dialog', async () => {
  const { page, row, sent, mock } = await setup()
  await row('Pellet').click({ button: 'right' })
  await page.getByText('PARAM_TableWindow_New_Group', { exact: true }).click()
  const dialog = page.getByRole('dialog')
  await expect.element(dialog.getByRole('textbox')).toHaveValue('102')
  expect(sent('param/table/free-id')).toEqual([{ param: 7, after: 12 }])
  const create = dialog.getByRole('button', { name: 'PARAM_TableWindow_New_Group_Action_Create' })
  mock.use({
    'param/table/add': () => {
      throw new ApiError({ code: 'Refused', message: 'too late', details: null })
    },
  })
  await create.click()
  await expect.element(dialog.getByText('too late')).toBeVisible()
  mock.use({ 'param/table/add': () => null })
  await create.click()
  await expect.element(dialog).not.toBeInTheDocument()
  expect(sent('param/table/add').at(-1)).toEqual({ view: 0, id: '102' })
})

test('duplicating with options keeps them in the settings', async () => {
  const { page, row, sent, settings } = await setup()
  await row('Pellet').click({ button: 'right' })
  await page.getByText('PARAM_TableWindow_Duplicate_Options').click()
  const dialog = page.getByRole('dialog')
  await expect.element(dialog.getByRole('textbox').first()).toHaveValue('1')
  await dialog.getByRole('textbox').first().fill('100')
  await dialog.getByRole('textbox').nth(1).fill('0')
  const apply = dialog.getByRole('button', { name: 'PARAM_TableWindow_Context_Duplicate_Header' })
  await userEvent.keyboard('{Tab}')
  await expect.element(apply).toHaveAttribute('aria-disabled', 'true')
  await dialog.getByRole('textbox').nth(1).fill('2')
  await dialog.getByText('PARAM_TableWindow_Duplicate_Toggle_Unrestricted').click()
  await apply.click()
  await vi.waitFor(() => expect(sent('param/table/duplicate')).toEqual([{ view: 0, group: 12 }]))
  expect(settings).toMatchObject({
    Param_Toolbar_Duplicate_Offset: 100,
    Param_Toolbar_Duplicate_Amount: 2,
    Param_TableGroupView_AllowDuplicateInject: true,
  })
})

test('the keys are for the group that is chosen by then', async () => {
  let group: number | null = 12
  const { page, row, sent } = await setup({}, { 'param/table/panel': () => ({ ...panel, group }) })
  await expect.element(row('Swords')).toBeVisible()
  const press = (id: string) => {
    const shortcut = [...shortcuts.values()].find((one) => one.id === id && one.context === 'param/tables')
    return shortcut!.run({} as Context)
  }
  press('Duplicate')
  await vi.waitFor(() => expect(sent('param/table/duplicate')).toEqual([{ view: 0, group: 12 }]))
  group = null
  press('Delete')
  await row('Pellet').click({ button: 'right' })
  await page.getByText('PARAM_TableWindow_Context_Action_Delete').click()
  await vi.waitFor(() => expect(sent('param/table/delete')).toEqual([{ view: 0, group: 12 }]))
})
