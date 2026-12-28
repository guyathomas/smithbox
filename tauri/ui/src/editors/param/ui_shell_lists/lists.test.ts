import { expect, test, vi } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { ApiError, type ListRow } from '$lib/api'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import { shortcuts } from '$lib/shell/define'
import type { ParamsPanel, RowsPanel } from '../../../bindings/ed-param/ui_shell_lists'
import { help } from '../ui_mass_edit/testing'
import DuplicateDialog from './DuplicateDialog.svelte'
import FindDialog from './FindDialog.svelte'
import { rowMenu } from './menus'
import Panel from './Panel.test.svelte'
import { listOutdated, panelOutdated, wholeNumber } from './shared'

setTexts({
  PARAM_RowWindow_Context_Same_ID_Warning: 'All {0}',
  PARAM_PasteMenu_Resulting_IDs: '{0} to {1}',
  PARAM_RowWindow_Hidden_Selection: '{0} selected, {1} hidden',
  PARAM_RowWindow_Context_Row_Selection_Count_TT: '{0} rows',
  PARAM_RowWindow_Find_Row_Missing: 'no {0}',
})

const params: ParamsPanel = {
  search: '',
  searchError: null,
  found: 2,
  total: 2,
  gameVersion: '1.16.0.1000',
  isOld: true,
  stayParams: [],
  hasFarModels: false,
  categoryRevision: 0,
  pins: [],
  active: null,
  version: 1,
  docs: [7],
}
const rows: RowsPanel = {
  param: 7,
  paramName: 'NpcParam',
  stay: null,
  search: '',
  searchError: null,
  found: 3,
  total: 3,
  active: { row: 11, id: 1, name: 'Wolf' },
  selected: 1,
  hiddenSelected: 0,
  resettable: 1,
  compareRow: null,
  compareField: null,
  pins: [],
  hasPins: false,
  version: 1,
  docs: [7],
  inGroups: false,
  group: null,
  hasChances: false,
  hasEditorLinks: false,
}

async function setup(which: 'params' | 'rows' | 'history', change: object = {}, more: MockHandlers = {}) {
  const lists = fakeLists({
    'param/params': [
      { id: 5, cells: ['General'], heading: true, open: true },
      { id: 7, cells: ['NpcParam*', 'NpcParam', 'NPC_PARAM_ST', ''] },
      { id: 8, cells: ['Bullet', 'Bullet', 'BULLET_PARAM_ST', ''] },
    ],
    'param/rows': [
      { id: 11, cells: ['1', 'Wolf'] },
      { id: 12, cells: ['2', 'Dog'] },
      { id: 13, cells: ['3', ''] },
    ],
  })
  lists.selected.add(11)
  lists.active = 11
  const settings: Record<string, unknown> = {
    Param_PasteThenSelect: true,
    Param_PasteAfterSelection: false,
    Param_Toolbar_Duplicate_Offset: 1,
    Param_Toolbar_Duplicate_Amount: 1,
  }
  const mock = mockBackend({
    ...lists.handlers,
    'param/params/panel': () => ({ ...params, ...change }),
    'param/rows/panel': () => ({ ...rows, ...change }),
    'param/params/search': () => null,
    'param/view/search': () => null,
    'param/row/duplicate-options': () => ({ fields: [{ field: 'spEffectID0', kinds: ['SpEffect'] }], targets: [] }),
    'param/rows/selected': () => [...lists.selected],
    'param/row/set-id': () => null,
    'param/row/rename': () => null,
    'param/row/paste': () => null,
    'param/row/duplicate': () => null,
    'param/clipboard': () => ({ param: 7, name: 'NpcParam', count: 2, minId: 10, maxId: 12 }),
    'settings/get': () => settings,
    'settings/set': ({ values }) => {
      Object.assign(settings, values)
      mock.emit({ kind: 'settings-changed', keys: Object.keys(values) })
      return null
    },
    ...more,
  })
  const page = await render(Panel, { which })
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

test.each(['id 1 && !selected', 'semijoin ID EquipParamAccessory ID !selected'])(
  'selecting a row changes membership in %s without changing the result count',
  async (search) => {
    const { mock, row, lists } = await setup('rows', { search })
    await expect.element(row('Wolf')).toBeVisible()
    lists.rows['param/rows'] = [{ id: 18, cells: ['1', 'Fox'] }, ...(lists.rows['param/rows'] ?? []).slice(1)]
    mock.emit({ kind: 'view-changed', project: 1, editor: 'param', view: 0, change: 'Selection' })
    await expect.element(row('Fox')).toBeVisible()
    await expect.element(row('Wolf')).not.toBeInTheDocument()
  },
)

test.each([
  'semijoin materialId01 EquipParamAccessory ID prop basicPrice 1000',
  'all && !propref materialId01 wolf',
  '!modifiedfilter',
])('a change in another param refreshes the panel and search results for %s in the same project', (search) => {
  const panel = panelOutdated(1, () => 0)
  const list = listOutdated(
    1,
    () => 0,
    () => search,
  )
  const docs = [7]
  const change = {
    kind: 'doc-changed' as const,
    project: 1,
    cause: { kind: 'Replace' as const },
    docs: [8],
    version: 2,
    ids: 'All' as const,
  }
  expect(panel(change, { docs, search })).toBe(true)
  expect(list(change, docs)).toBe('list')
  expect(panel({ ...change, project: 2 }, { docs, search })).toBe(false)
  expect(list({ ...change, project: 2 }, docs)).toBeUndefined()
  expect(panel(change, { docs, search: 'name semijoin' })).toBe(false)
  expect(
    listOutdated(
      1,
      () => 0,
      () => 'name propref',
    )(change, docs),
  ).toBeUndefined()
})

test('a filtered selection is explicit and can be narrowed without editing or deleting rows', async () => {
  const { page, sent } = await setup(
    'rows',
    { selected: 3, hiddenSelected: 2 },
    { 'param/rows/keep-visible': () => null },
  )
  await expect.element(page.getByText('3 selected, 2 hidden')).toBeVisible()
  expect(sent('param/rows/keep-visible')).toEqual([])
  await page.getByRole('button', { name: 'PARAM_RowWindow_Keep_Visible' }).click()
  await vi.waitFor(() => expect(sent('param/rows/keep-visible')).toEqual([{ view: 0 }]))
  expect(sent('param/row/delete')).toEqual([])
})

test('wrapped names move later rows and can return to compact single lines without borders', async () => {
  const { lists, mock, settings, row } = await setup('rows')
  const long = 'A long name for a weapon '.repeat(9)
  lists.rows['param/rows'] = [
    { id: 11, cells: ['1', long] },
    { id: 12, cells: ['2', 'Dog'] },
    { id: 13, cells: ['3', 'Wolf'] },
  ]
  lists.changed(mock)
  const first = row('A long name')
  const next = row('Dog')
  const rect = () => first.element().getBoundingClientRect()
  const height = () => next.element().getBoundingClientRect().height
  const border = () => getComputedStyle(first.element().querySelector('.line')!).boxShadow
  await vi.waitFor(() => {
    expect(rect().height).toBeGreaterThan(height())
    expect(next.element().getBoundingClientRect().top).toBeGreaterThanOrEqual(rect().bottom - 1)
    expect(border()).not.toBe('none')
  })
  const normal = height()
  Object.assign(settings, {
    ParamEditor_Row_List_Enable_Line_Wrapping: false,
    ParamEditor_Enable_Compact_Mode: true,
    ParamEditor_Enable_Table_Borders: false,
  })
  mock.emit({ kind: 'settings-changed', keys: Object.keys(settings) })
  await vi.waitFor(() => {
    expect(height()).toBeLessThan(normal)
    expect(rect().height).toBe(height())
    expect(border()).toBe('none')
  })
})

test('the text of the game after the name, and what refers to a row', async () => {
  const use = { editor: 'param', text: 'Shop / equipId / 5 Bone', command: 'param/select/-1/Shop/5' }
  const { page, sent, row, lists, mock } = await setup(
    'rows',
    {},
    {
      'param/references/text-of-row': () => 'text/select/English/item/11.fmg/1',
      'param/references/uses': () => [use],
      'project/navigate': () => null,
    },
  )
  lists.rows['param/rows'] = [
    { id: 11, cells: ['1', 'Wolf', '', 'Lone Wolf'] },
    { id: 12, cells: ['2', 'Dog'] },
  ]
  lists.changed(mock)
  await expect.element(row('Lone Wolf')).toHaveTextContent('1 Wolf <Lone Wolf>')
  await expect.element(row('Dog')).toHaveTextContent('2 Dog')

  const goTo = page.getByRole('menuitem', { name: 'PARAM_RowDecorator_Action_Go_To_Text' })
  await row('Lone Wolf').click({ button: 'right' })
  await goTo.click()
  await vi.waitFor(() => expect(sent('project/navigate')).toEqual(['text/select/English/item/11.fmg/1']))
  expect(sent('param/references/text-of-row')).toEqual([11])

  await row('Dog').click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'PARAM_RowWindow_Context_Search_Header' }).click()
  expect(goTo.query()).toBeNull()
  await page.getByRole('menuitem', { name: 'PARAM_ReverseLookup_Search_for_References' }).click()
  await page.getByRole('button', { name: use.text }).click()
  expect(sent('param/references/uses')).toEqual([{ param: 'NpcParam', id: 2 }])
  await vi.waitFor(() => expect(sent('project/navigate')).toHaveLength(2))
})

test.each([
  ['Bullet', 'Projectile', 'projectile/select/Bullet/2'],
  ['CharaInitParam', 'FaceGen', 'facegen/select/FaceParam/700'],
])('Jump from %s follows the clicked row and hides actions without a target', async (paramName, editor, command) => {
  const label = `PARAM_RowWindow_Context_Action_Open_In_${editor}_Editor`
  const { row, sent } = await setup(
    'rows',
    { paramName, hasEditorLinks: true },
    {
      'param/rows/jumps': (id) => (id === 12 ? [{ label, command }] : []),
      'project/navigate': () => null,
    },
  )
  const jump = screen.getByRole('menuitem', { name: 'PARAM_RowWindow_Context_Jump_Header' })
  await row('Dog').click({ button: 'right' })
  await jump.click()
  await screen.getByRole('menuitem', { name: label }).click()
  await vi.waitFor(() => expect(sent('project/navigate')).toEqual([command]))
  expect(sent('param/rows/jumps')).toEqual([12, 12])
  await row('Wolf').click({ button: 'right' })
  await expect.element(screen.getByRole('menuitem', { name: 'PARAM_RowWindow_Context_Search_Header' })).toBeVisible()
  expect(jump.query()).toBeNull()
})

test('Jump does not follow a face that changed while the menu was open', async () => {
  let face = 100
  const { row, sent } = await setup(
    'rows',
    { hasEditorLinks: true },
    {
      'param/rows/jumps': () => [{ label: 'Face', command: 'facegen/select/FaceParam/' + face }],
      'project/navigate': () => null,
    },
  )
  await row('Wolf').click({ button: 'right' })
  await screen.getByRole('menuitem', { name: 'PARAM_RowWindow_Context_Jump_Header' }).click()
  face = 200
  await screen.getByRole('menuitem', { name: 'Face', exact: true }).click()
  await vi.waitFor(() => expect(sent('param/rows/jumps')).toEqual([11, 11]))
  expect(sent('project/navigate')).toHaveLength(0)
  expect(sent('page/error')).toHaveLength(0)
})

test('a search that fails keeps every param and says why', async () => {
  const { page, row } = await setup('params', { search: 'param (', searchError: 'missing )' })
  await expect.element(page.getByRole('alert')).toHaveTextContent('PARAM_SE_Error_Search_Header missing )')
  await expect.element(row('Bullet')).toBeVisible()
})

test('a closed heading and the search are arguments of the list', async () => {
  const { page, sent } = await setup('params', { search: 'npc' })
  await page.getByText('General').click()
  await vi.waitFor(() =>
    expect(sent('list/refresh').at(-1)).toMatchObject({ args: { view: 0, search: 'npc', closed: [5] } }),
  )
  await page.getByText('General').click()
  await vi.waitFor(() => expect(sent('list/refresh').at(-1)).toMatchObject({ args: { closed: [] } }))
})

test('changing categories refreshes an open list and actions on a repeated param address its document', async () => {
  const change = { categoryRevision: 0 }
  const { page, row, lists, mock, sent } = await setup('params', change, {
    'param/reset-preview': () => ({ changed: 1, removed: 0, restored: 0 }),
    'param/params/export': () => 'NpcParam.param',
  })
  await expect.element(row('Bullet')).toBeVisible()
  lists.rows['param/params'] = [
    ...(lists.rows['param/params'] ?? []),
    { id: 14, cells: ['Characters'], heading: true, open: true },
    { id: 15, cells: ['NpcParam*', 'NpcParam', 'NPC_PARAM_ST', '', '7'] },
  ]
  change.categoryRevision++
  mock.emit({ kind: 'view-changed', project: 1, editor: 'param', view: 0, change: 'Filter' })
  await expect.element(page.getByText('Characters')).toBeVisible()
  await row('NpcParam').nth(1).click({ button: 'right' })
  await page.getByText('PARAM_ParamWindow_Context_Action_Reset_To_Vanilla').click()
  await page.getByRole('button', { name: 'INTERFACE_Message_Box_Cancel' }).click()
  expect(sent('param/reset-preview')).toEqual([{ param: 7 }])
  await row('NpcParam').nth(1).click({ button: 'right' })
  await page.getByText('PARAM_ParamWindow_Context_Action_Export_Loose_Param').click()
  await vi.waitFor(() => expect(sent('param/params/export')).toEqual([{ param: 7 }]))
})

test('a reset asks with what it changes', async () => {
  const reset = vi.fn(() => null)
  const { page, row } = await setup(
    'params',
    {},
    {
      'param/reset-preview': () => ({ changed: 1, removed: 2, restored: 3 }),
      'param/reset': reset,
    },
  )
  await row('Bullet').click({ button: 'right' })
  await page.getByText('PARAM_ParamWindow_Context_Action_Reset_To_Vanilla').click()
  await page.getByRole('button', { name: 'INTERFACE_Message_Box_Cancel' }).click()
  expect(reset).not.toHaveBeenCalled()
  await row('Bullet').click({ button: 'right' })
  await page.getByText('PARAM_ParamWindow_Context_Action_Reset_To_Vanilla').click()
  await page.getByRole('button', { name: 'PARAM_ParamWindow_Reset_Accept' }).click()
  await vi.waitFor(() => expect(reset).toHaveBeenCalledOnce())
})

test('Alt+click edits an ID in the list, and Escape leaves it', async () => {
  const { page, row, sent } = await setup('rows')
  await row('Dog')
    .getByText('2')
    .click({ modifiers: ['Alt'] })
  const field = page.getByRole('textbox', { name: 'PARAM_RowWindow_Col_ID' })
  await expect.element(field).toHaveFocus()
  await field.fill('9')
  await userEvent.keyboard('{Escape}')
  await expect.element(field).not.toBeInTheDocument()
  expect(sent('param/row/set-id')).toEqual([])

  await row('Dog')
    .getByText('Dog')
    .click({ modifiers: ['Alt'] })
  await page.getByRole('textbox', { name: 'PARAM_RowWindow_Col_Name' }).fill('Cat')
  await userEvent.keyboard('{Enter}')
  await vi.waitFor(() => expect(sent('param/row/rename')).toEqual([{ view: 0, rows: [12], name: 'Cat' }]))
  await expect.element(page.getByRole('textbox', { name: 'PARAM_RowWindow_Col_Name' })).not.toBeInTheDocument()
})

test('a refused ID keeps the field and shows the reason', async () => {
  const { page, row } = await setup(
    'rows',
    {},
    {
      'param/row/set-id': () => {
        throw new ApiError({ code: 'Invalid', message: 'no number', details: null })
      },
    },
  )
  await row('Dog')
    .getByText('2')
    .click({ modifiers: ['Alt'] })
  await page.getByRole('textbox', { name: 'PARAM_RowWindow_Col_ID' }).fill('x')
  await userEvent.keyboard('{Enter}')
  await expect.element(page.getByText('no number')).toBeVisible()
  await expect.element(page.getByRole('textbox', { name: 'PARAM_RowWindow_Col_ID' })).toHaveValue('x')
})

test.each([true, false])('first open offers row names and remembers the choice, accept %s', async (accept) => {
  const change = { namePrompt: { language: 'English', label: 'English' } }
  const { page, sent } = await setup('params', change, {
    'param/names/import': () => ({ message: 'done', notes: [], files: [], changed: 4, added: 0 }),
    'param/params/names-answered': () => {
      Reflect.deleteProperty(change, 'namePrompt')
      return null
    },
  })
  const action = page.getByRole('button', { name: accept ? 'PARAM_RowNames_Import_Now' : 'PARAM_RowNames_Skip' })
  await action.click()
  await expect.element(action).not.toBeInTheDocument()
  expect(sent('param/params/names-answered')).toHaveLength(1)
  expect(sent('param/names/import')).toEqual(
    accept ? [{ param: null, from: { kind: 'App', language: 'English' } }] : [],
  )
})

test('the ID and name of several rows are set only by Apply, and only what was changed', async () => {
  const { page, row, sent, lists } = await setup('rows', { selected: 2 })
  lists.selected.add(13)
  await row('Wolf').click({ button: 'right' })
  await page.getByText('PARAM_RowWindow_Edit_Row').click()
  const dialog = page.getByRole('dialog')
  await dialog.getByRole('textbox').first().fill('5')
  await userEvent.keyboard('{Tab}')
  await expect.element(dialog.getByText('All 2')).toBeVisible()
  expect(sent('param/row/set-id')).toEqual([])
  // Whatever is selected meanwhile
  lists.selected.clear()
  await dialog.getByRole('button', { name: 'KIT_Apply' }).click()
  await vi.waitFor(() => expect(sent('param/row/set-id')).toEqual([{ view: 0, rows: [11, 13], id: '5' }]))
  expect(sent('param/row/rename')).toEqual([])
})

test('one edit applies a new ID and name together', async () => {
  const { page, row, sent } = await setup('rows')
  await row('Wolf').click({ button: 'right' })
  await page.getByText('PARAM_RowWindow_Edit_Row').click()
  const dialog = page.getByRole('dialog')
  await dialog.getByRole('textbox').first().fill('55')
  await dialog.getByRole('textbox').nth(1).fill('White wolf')
  await dialog.getByRole('button', { name: 'KIT_Apply' }).click()
  await vi.waitFor(() =>
    expect(sent('param/row/rename')).toEqual([{ view: 0, rows: [11], name: 'White wolf', id: '55' }]),
  )
  expect(sent('param/row/set-id')).toEqual([])
})

test('pasting: the row and the offset follow each other', async () => {
  const { page, mock, sent } = await setup('rows')
  await expect.element(page.getByText('Wolf')).toBeVisible()
  mock.emit({ kind: 'navigate', project: 1, command: 'param/menu/ctrlVPopup' })
  const dialog = page.getByRole('dialog')
  const [id, offset] = [dialog.getByRole('textbox').first(), dialog.getByRole('textbox').nth(1)]
  await expect.element(id).toHaveValue('10')
  await id.fill('110')
  await userEvent.keyboard('{Tab}')
  await expect.element(offset).toHaveValue('100')
  await expect.element(dialog.getByRole('status')).toHaveTextContent('110 to 112')
  await offset.fill('x')
  await userEvent.keyboard('{Tab}')
  const submit = dialog.getByRole('button', { name: 'PARAM_PasteMenu_Action_Submit' })
  await expect.element(submit).toHaveAttribute('aria-disabled', 'true')
  await offset.fill('5')
  await userEvent.keyboard('{Tab}')
  await submit.click()
  await vi.waitFor(() =>
    expect(sent('param/row/paste')).toEqual([{ view: 0, place: { kind: 'Offset', offset: '5' }, select: true }]),
  )
})

test('rows of another param are not pasted', async () => {
  const { page, mock } = await setup(
    'rows',
    {},
    {
      'param/clipboard': () => ({ param: 8, name: 'Bullet', count: 1, minId: 1, maxId: 1 }),
      'param/view/select-param': () => null,
    },
  )
  await expect.element(page.getByText('Wolf')).toBeVisible()
  mock.emit({ kind: 'navigate', project: 1, command: 'param/menu/ctrlVPopup' })
  await expect.element(page.getByRole('button', { name: 'PARAM_PasteMenu_Action_Go_To_Param' })).toBeVisible()
  await expect.element(page.getByRole('button', { name: 'PARAM_PasteMenu_Action_Submit' })).not.toBeInTheDocument()
})

test('duplicate options wait for the current settings and ignore an earlier dialog', async () => {
  let previous!: (values: { Param_Toolbar_Duplicate_Offset: number }) => void
  const mock = mockBackend({
    'settings/get': () => new Promise((resolve) => (previous = resolve)),
  } as MockHandlers)
  const page = await render(DuplicateDialog, { open: true, duplicate: async () => {} })
  const dialog = page.getByRole('dialog')
  await vi.waitFor(() => expect(previous).toBeDefined())
  await expect.element(dialog.getByRole('status')).toBeVisible()
  await expect.element(dialog.getByRole('textbox')).not.toBeInTheDocument()
  await page.rerender({ open: false })
  mock.use({
    'settings/get': () => {
      throw new Error('Unavailable')
    },
  })
  await page.rerender({ open: true })
  const failure = dialog.getByRole('alert')
  await expect.element(failure).toBeVisible()
  expect(failure.element().textContent).toContain('Unavailable')
  mock.use({ 'settings/get': () => ({ Param_Toolbar_Duplicate_Offset: 10 }) })
  await dialog.getByRole('button', { name: 'EDITOR_Fault_Retry' }).click()
  const offset = dialog.getByRole('textbox').first()
  await expect.element(offset).toHaveValue('10')
  await offset.fill('25')
  await userEvent.keyboard('{Tab}')
  previous({ Param_Toolbar_Duplicate_Offset: 1 })
  await new Promise((resolve) => setTimeout(resolve, 0))
  await expect.element(offset).toHaveValue('25')
  const apply = dialog.getByRole('button', { name: 'PARAM_RowWindow_Context_Duplicate_Header' })
  await offset.fill('-2147483649')
  await userEvent.keyboard('{Tab}')
  await expect.element(apply).toHaveAttribute('aria-disabled', 'true')
  await offset.fill('-2147483648')
  await userEvent.keyboard('{Tab}')
  await expect.element(apply).not.toHaveAttribute('aria-disabled', 'true')
})

test('duplicating with options keeps them in the settings', async () => {
  const { page, row, sent, settings, lists } = await setup('rows')
  await row('Wolf').click({ button: 'right' })
  await page.getByText('PARAM_RowWindow_Duplicate_Options').click()
  const dialog = page.getByRole('dialog')
  await expect.element(dialog.getByRole('textbox').first()).toHaveValue('1')
  await dialog.getByRole('textbox').first().fill('100')
  await dialog.getByText('PARAM_Duplicate_Reference_SpEffect').click()
  lists.selected.clear()
  await dialog.getByRole('button', { name: 'PARAM_RowWindow_Context_Duplicate_Header' }).click()
  await vi.waitFor(() => expect(sent('param/row/duplicate')).toEqual([{ view: 0, rows: [11] }]))
  expect(settings).toMatchObject({
    Param_Toolbar_Duplicate_Offset: 100,
    Param_Toolbar_Duplicate_AffectSpEffectField: true,
    Param_Toolbar_Duplicate_AffectAttackField: false,
  })
})

test('a click on a step of the history undoes or redoes up to it', async () => {
  const step = (id: number, name: string) => ({ id, name, details: null })
  const { page, sent } = await setup(
    'history',
    {},
    {
      'edit/steps': () => ({
        version: 1,
        refused: null,
        undo: [step(2, 'Second'), step(1, 'First')],
        redo: [step(3, 'Third')],
      }),
      'edit/undo-to': () => ({ docs: [7], ids: 'All', reveal: null }),
      'edit/redo-to': () => ({ docs: [7], ids: 'All', reveal: null }),
    },
  )
  await page.getByRole('button', { name: 'First' }).click()
  await page.getByRole('button', { name: 'Third' }).click()
  expect(sent('edit/undo-to')).toEqual([{ editor: 'param', view: 0, step: 1 }])
  expect(sent('edit/redo-to')).toEqual([{ editor: 'param', view: 0, step: 3 }])
  await expect.element(page.getByRole('button', { name: 'Second' })).toHaveAttribute('aria-current', 'step')
})

test('the menu of a row that was selected by the click itself is for that row alone', () => {
  const row: ListRow = {
    id: 12,
    cells: ['2', 'Dog'],
    vanilla: 'Added',
    depth: 0,
    open: null,
    heading: false,
    selected: false,
    active: false,
  }
  const items = rowMenu(row, { ...rows, selected: 5, resettable: 5 }, {}, [], {} as never)
  expect(items[0]).toEqual({ heading: '1 rows' })
  const revert = items.find((item) => item !== '-' && 'label' in item && item.label.includes('Revert'))
  expect(revert).toMatchObject({ disabled: true })
})

test('a search for fields leaves the lists as they are', () => {
  const outdated = listOutdated(1, () => 0)
  const filter = { kind: 'view-changed', project: 1, editor: 'param', view: 0, change: 'Filter' } as const
  expect(outdated(filter, [7])).toBe('rows')
  const selection = { ...filter, change: 'Selection' } as const
  for (const text of [
    'selected',
    ' !selected',
    'id 1&&selected&&name wolf',
    'all && !semijoin ID EquipParamWeapon ID selected',
    'semijoin ID A ID semijoin ID B ID !selected',
  ]) {
    expect(
      listOutdated(
        1,
        () => 0,
        () => text,
      )(selection, [7]),
    ).toBe('list')
  }
  expect(
    listOutdated(
      1,
      () => 0,
      () => 'name selected',
    )(selection, [7]),
  ).toBe('rows')
  expect(outdated({ ...filter, view: 1 }, [7])).toBeUndefined()
  expect(outdated({ kind: 'files-changed', project: 1, unsaved: [] }, [7])).toBe('rows')
})

test('whole numbers', () => {
  expect(['5', ' -3 ', '+4', '1.5', '', '1e3', 'x'].map(wholeNumber)).toEqual([5, -3, 4, ...Array(4).fill(undefined)])
})

test('a pinned row is edited where it was clicked, and only there', async () => {
  const { page, sent } = await setup('rows', { pins: [1, 2, 3] })
  const pinned = page.getByRole('listbox', { name: 'PARAM_RowWindow_Pinned' })
  await pinned.getByText('Dog').click({ modifiers: ['Alt'] })
  const fields = page.getByRole('textbox', { name: 'PARAM_RowWindow_Col_Name' })
  await expect.element(fields).toHaveFocus()
  expect(pinned.getByRole('textbox').elements()).toHaveLength(1)
  await fields.fill('Cat')
  await userEvent.keyboard('{Enter}')
  await vi.waitFor(() => expect(sent('param/row/rename')).toEqual([{ view: 0, rows: [12], name: 'Cat' }]))
})

test('comparing with a row leaves the field that is compared', async () => {
  const { page, row, sent } = await setup('rows', {}, { 'param/rows/compare': () => null })
  await row('Dog').click({ button: 'right' })
  await page.getByText('PARAM_RowWindow_Context_Comparison_Header').click()
  await page.getByText('PARAM_RowWindow_Context_Action_Set_Compare_Row', { exact: true }).click()
  await vi.waitFor(() => expect(sent('param/rows/compare')).toEqual([{ view: 0, row: 12 }]))
})

test('the list gets a search before the panel says so', async () => {
  const { page, sent } = await setup('rows')
  await expect.element(page.getByText('Wolf')).toBeVisible()
  await page.getByRole('search').getByRole('textbox').fill('dog')
  await userEvent.keyboard('{Enter}')
  await vi.waitFor(() => expect(sent('list/refresh').at(-1)).toMatchObject({ args: { param: 7, search: 'dog' } }))
  expect(sent('param/view/search')).toEqual([{ view: 0, param: 7, rows: 'dog', fields: null }])
})

test.each([
  { where: 'another view', project: 1, view: 1 },
  { where: 'another project', project: 2, view: 0 },
])('dragging selected rows into $where cannot move its selection', async ({ project, view }) => {
  const { page, sent } = await setup('rows', {}, { 'param/row/move': () => null })
  const other = await render(Panel, { which: 'rows', project, view })
  page.container.style.cssText = 'position: fixed; top: 0; left: 0; width: 48vw'
  other.container.style.cssText = 'position: fixed; top: 0; right: 0; width: 48vw'
  const here = screen.elementLocator(page.container)
  const there = screen.elementLocator(other.container)
  const wolf = here.getByRole('option', { name: /Wolf/ })
  await expect.element(wolf).toHaveAttribute('aria-selected', 'true')
  await wolf.dropTo(there.getByRole('option', { name: /Dog/ }))
  await wolf.dropTo(here.getByRole('option', { name: /3/ }))
  await vi.waitFor(() => expect(sent('param/row/move')).toMatchObject([{ view: 0, rows: null, target: 13 }]))
})

test('nothing is dropped beside a pinned row that is at the top only because it is pinned', async () => {
  const { page, row, sent } = await setup(
    'rows',
    { pins: [1] },
    {
      'settings/get': () => ({ ParamEditor_Row_List_Pinned_Stay_Visible: false }),
      'param/row/move': () => null,
    },
  )
  await expect.element(row('Wolf')).toBeVisible()
  await expect.element(page.getByRole('listbox', { name: 'PARAM_RowWindow_Pinned' })).not.toBeInTheDocument()
  page.getByRole('listbox').element().setPointerCapture = () => {}
  const at = (name: string) => {
    const box = row(name).element().getBoundingClientRect()
    return { clientX: box.left + 20, clientY: box.bottom - 2 }
  }
  const send = (type: string, target: EventTarget, place: { clientX: number; clientY: number }) => {
    const buttons = type === 'pointerup' ? 0 : 1
    target.dispatchEvent(new PointerEvent(type, { bubbles: true, isPrimary: true, pointerId: 1, buttons, ...place }))
  }
  const drag = (from: string, to: string) => {
    send('pointerdown', row(from).element(), at(from))
    send('pointermove', window, { ...at(to), clientX: at(to).clientX + 9 })
    send('pointermove', window, at(to))
    send('pointerup', window, at(to))
  }
  drag('3', 'Wolf')
  drag('3', 'Dog')
  await vi.waitFor(() => expect(sent('param/row/move')).toHaveLength(1))
  expect(sent('param/row/move')).toMatchObject([{ target: 12, after: true }])
})

test('an ID that no row can have is said to be missing', async () => {
  const find = vi.fn(() => null)
  const page = await render(FindDialog, { open: true, find: async () => find() !== null })
  await page.getByRole('textbox').fill('3000000000')
  await userEvent.keyboard('{Enter}')
  await expect.element(page.getByText('no 3000000000')).toBeVisible()
  expect(find).not.toHaveBeenCalled()
})

test('of a table group: the chance of each row, and Delete stays in the group', async () => {
  const { page, mock, row, sent, lists } = await setup(
    'rows',
    { inGroups: true, group: 1, hasChances: true, compareField: 'weight' },
    { 'param/table/delete-rows': () => null },
  )
  lists.rows['param/rows'] = [
    { id: 11, cells: ['1', 'Wolf', '3', '100.000%', 'Weight 3', 'Lone Wolf'] },
    { id: 12, cells: ['1', 'Dog', '0', '0%', 'Weight 0'] },
  ]
  lists.changed(mock)
  await expect.element(page.getByText('PARAM_RowWindow_Col_Chance')).toBeVisible()
  await expect.element(row('Wolf').getByText('100.000%')).not.toHaveClass('never')
  await expect.element(row('Dog').getByText('0%')).toHaveClass('never')
  await expect.element(row('Wolf')).toHaveTextContent('1 Wolf <Lone Wolf> 3 100.000%')
  await expect.element(row('Dog')).toHaveTextContent('1 Dog 0 0%')
  await row('Wolf').click({ button: 'right' })
  await page.getByText('PARAM_RowWindow_Context_Action_Delete').click()
  await vi.waitFor(() => expect(sent('param/table/delete-rows')).toEqual([{ view: 0 }]))
  expect(sent('param/row/delete')).toEqual([])
  expect(sent('list/open')[0]).toMatchObject({ args: { group: 1 } })
})

test('without a table group the list says that one has to be chosen', async () => {
  const { page, mock, lists } = await setup('rows', { inGroups: true, group: null })
  lists.rows['param/rows'] = []
  lists.changed(mock)
  await expect.element(page.getByText('PARAM_RowWindow_Select_Table_Group_Hint')).toBeVisible()
})

test('keys that are for the rows work in the list of table groups too', async () => {
  await setup('rows')
  const keys = [...shortcuts.values()].filter((shortcut) => shortcut.context?.includes('param/tables'))
  expect(keys.map((shortcut) => shortcut.id)).toEqual(['SelectAll', 'Copy', 'Paste', 'Jump'])
})

test('a param without rows has the menu of the list also on what it says', async () => {
  const { page, lists, mock } = await setup('rows', { found: 0, total: 0, active: null, selected: 0 })
  lists.selected.clear()
  lists.rows['param/rows'] = []
  lists.changed(mock)
  const text = page.getByText('PARAM_RowWindow_No_Rows')
  await expect.element(text).toBeVisible()
  const { x, y, width, height } = text.element().getBoundingClientRect()
  const [clientX, clientY] = [x + width / 2, y + height / 2]
  const how = { bubbles: true, cancelable: true, button: 2, clientX, clientY }
  document.elementFromPoint(clientX, clientY)!.dispatchEvent(new MouseEvent('contextmenu', how))
  await expect.element(page.getByText('PARAM_RowWindow_Context_Action_Paste')).toBeVisible()
})

test('the autofill menus write the searches', async () => {
  const more = { 'param/mass-edit/help': () => help }
  const params = await setup('params', {}, more)
  await params.page.getByRole('button', { name: 'PARAM_MassEdit_AutoFill_Select_Params' }).click()
  await params.page.getByRole('textbox', { name: 'param: param name' }).fill('Npc.*')
  await params.page.getByRole('button', { name: 'param', exact: true }).click()
  await vi.waitFor(() => expect(params.sent('param/params/search')).toEqual([{ view: 0, text: 'param Npc.*' }]))
  await params.page.unmount()

  const { page, sent } = await setup('rows', {}, more)
  await page.getByRole('button', { name: 'PARAM_MassEdit_AutoFill_Select_Rows' }).click()
  await page.getByRole('button', { name: 'modified', exact: true }).click()
  await vi.waitFor(() =>
    expect(sent('param/view/search')).toEqual([{ view: 0, param: 7, rows: 'modified', fields: null }]),
  )
  await vi.waitFor(() => expect(sent('list/refresh').at(-1)).toMatchObject({ args: { search: 'modified' } }))
})

test('the menu of a row leads to the command palette', async () => {
  const { page, row, lists } = await setup('rows', {}, { 'param/mass-edit/help': () => help })
  const popup = screen.getByRole('dialog', { name: 'PARAM_MassEdit_Header' })
  const input = popup.getByRole('textbox', { name: 'PARAM_MassEdit_Menu_Input' })
  await row('Dog').click({ button: 'right' })
  await page.getByText('PARAM_RowWindow_Context_MassEdit_Header').click()
  await page.getByText('PARAM_RowWindow_Context_Action_Command_Palette').click()
  await expect.element(input).toHaveValue('selection: ')
  expect([...lists.selected]).toEqual([12])
  await userEvent.keyboard('{Escape}{Escape}')

  await row('Dog').click({ button: 'right' })
  await page.getByText('PARAM_RowWindow_Context_MassEdit_Header').click()
  await page.getByText('PARAM_RowWindow_Context_Autofill_Header').click()
  await popup.getByRole('button', { name: 'clear', exact: true }).click()
  await expect.element(input).toHaveValue('selection: clear;')
  await userEvent.keyboard('{Escape}{Escape}')
  await expect.element(popup).not.toBeInTheDocument()
})

test('comparison conflicts outrank the filter for text, and the chosen row backgrounds preserve both text colors', async () => {
  const { row, mock, lists, settings } = await setup(
    'rows',
    {},
    {
      'param/filter/load': () => ({
        loaded: true,
        problem: null,
        enabled: true,
        mode: 'Any',
        active: true,
        rules: [],
        params: 1,
        rows: 1,
        round: 1,
        version: 1,
        docs: [7],
      }),
      'param/filter/marks': () => ({
        round: 1,
        params: [],
        rows: [
          { row: 11, filter: true, others: 'Conflict' },
          { row: 12, filter: false, others: 'Changed' },
        ],
      }),
    },
  )
  lists.rows['param/rows'] = [
    { id: 11, cells: ['1', 'Both'], vanilla: 'Modified' },
    { id: 12, cells: ['2', 'Theirs'], vanilla: 'Unchanged' },
    { id: 13, cells: ['3', 'Ours'], vanilla: 'Added' },
    { id: 14, cells: ['4', 'Edited'], vanilla: 'Modified' },
  ]
  lists.changed(mock)
  Object.assign(settings, { ParamEditor_Row_List_Display_Modified_Row_Bg: true })
  mock.emit({ kind: 'settings-changed', keys: Object.keys(settings) })
  const line = (name: string) => row(name).element().querySelector<HTMLElement>('.line')!
  await vi.waitFor(() => expect(line('Both').dataset.filtered).toBe('true'))
  const list = line('Both').closest('[role="listbox"]') as HTMLElement
  list.style.setProperty('--ImGui_AuxConflict_Text', 'rgb(11, 22, 33)')
  list.style.setProperty('--ImGui_AuxAdded_Text', 'rgb(22, 33, 44)')
  list.style.setProperty('--ImGui_Vanilla_Added_Text', 'rgb(33, 44, 55)')
  list.style.setProperty('--ImGui_Vanilla_Modified_Text', 'rgb(44, 55, 66)')
  list.style.setProperty('--ParamRowDiffBackgroundColor', 'rgb(55, 66, 77)')
  list.style.setProperty('--ParamRowModifiedFilterBackgroundColor', 'rgb(66, 77, 88)')
  const foreground = (name: string) => getComputedStyle(line(name).querySelector(':scope > span > span')!).color
  const background = (name: string) => getComputedStyle(line(name)).backgroundColor
  expect(foreground('Both')).toBe('rgb(11, 22, 33)')
  expect(foreground('Theirs')).toBe('rgb(22, 33, 44)')
  expect(foreground('Ours')).toBe('rgb(33, 44, 55)')
  expect(foreground('Edited')).toBe('rgb(44, 55, 66)')
  expect(background('Ours')).toBe('rgb(55, 66, 77)')
  expect(background('Edited')).toBe('rgb(55, 66, 77)')
  expect(background('Both')).toBe('rgb(66, 77, 88)')
  expect(background('Theirs')).toBe('rgba(0, 0, 0, 0)')
  settings.ParamEditor_Row_List_Display_Modified_Row_Bg = false
  mock.emit({ kind: 'settings-changed', keys: Object.keys(settings) })
  await vi.waitFor(() => expect(background('Edited')).toBe('rgba(0, 0, 0, 0)'))
  expect(foreground('Both')).toBe('rgb(11, 22, 33)')
})
