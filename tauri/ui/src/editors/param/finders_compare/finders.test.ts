import type { Component } from 'svelte'
import { expect, test, vi } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { ApiError, projectApi, type ListRow } from '$lib/api'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { isAction, type MenuItem } from '$lib/kit/menu'
import { fakeLists, type FakeRow } from '$lib/kit/testing'
import type {
  CompareProjects,
  FilterMarks,
  FilterPanel,
  FindState,
  ReportState,
} from '../../../bindings/ed-param/finders_compare'
import Comparison from './Comparison.svelte'
import { help } from '../ui_mass_edit/testing'
import { findValue } from './find'
import { newForm, onlyField, rowIndex, searchOf, termOf } from './finders'
import Finders from './Finders.svelte'
import { comparisonMenu } from './menus'
import ModifiedFilter from './ModifiedFilter.svelte'
import Page from './Page.test.svelte'
import { keptOf, loadOther } from './state.svelte'

setTexts({
  PARAM_Find_Result_Count: '{0} in {1}',
  PARAM_Find_Results_Cut: 'first {0}',
  PARAM_Find_Results_Gone: '{0} deleted',
  PARAM_Find_Unknown_Targets: 'no {0}',
  PARAM_Find_Target_Remove: 'Remove {0}',
  PARAM_ModifiedFilter_Rule_Title: 'Rule {0}',
  PARAM_ModifiedFilter_Rule_Failed: 'nothing in {0}: {1}',
  PARAM_ModifiedFilter_Result_Count: '{0} rows in {1}',
  PARAM_ComparisonReport_Summary: '{0} of {1} from {2}',
})

const found: FindState = {
  run: 5,
  search: { kind: 'FieldValues', text: '100', range: false, start: '', end: '', firstOnly: false },
  targets: [],
  unknown: [],
  params: 2,
  total: 2,
  listed: 2,
  gone: 0,
}
const panel: FilterPanel = {
  loaded: true,
  problem: null,
  enabled: true,
  mode: 'Any',
  active: true,
  rules: [
    { id: 21, enabled: true, params: '', rows: 'prop sortId 0', count: 3, error: null, failed: 0 },
    { id: 22, enabled: true, params: 'Bullet', rows: 'prop x', count: 0, error: 'no field x', failed: 1 },
  ],
  params: 1,
  rows: 3,
  round: 1,
  version: 1,
  docs: [7],
}
const projects: CompareProjects = {
  version: '1.16',
  vanilla: '1.15',
  loaded: [{ name: 'Other', guid: 'other', version: '1.10' }],
  available: [
    { guid: 'other', name: 'Other', path: 'C:/other', loaded: true },
    { guid: 'more', name: 'More', path: 'C:/more', loaded: false },
  ],
}
const report: ReportState = {
  run: 9,
  against: 'Vanilla',
  targets: [],
  unknown: [],
  params: 4,
  different: 1,
  lines: 2,
  warnings: [],
}

let project = 100

async function setup(page: Component, more: MockHandlers = {}, rows: Record<string, FakeRow[]> = {}) {
  const id = ++project
  const lists = fakeLists({
    'param/find': [
      { id: 0, cells: ['Bullet', '100', 'Arrow', 'atkId_Bullet', 'Attack', '100'] },
      { id: 1, cells: ['NpcParam', '7', '', 'hp', '', '100'] },
    ],
    'param/filter/results': [
      { id: 7, cells: ['Bullet', '3'], open: false },
      { id: 8, cells: ['NpcParam', '1'], open: false },
    ],
    'param/report': [
      { id: 0, cells: ['[Bullet]'] },
      { id: 1, cells: ['    [hp]: 1 -> 2'] },
    ],
    ...rows,
  })
  const mock = mockBackend({
    ...lists.handlers,
    'param/find/state': () => null,
    'param/find/run': () => found,
    'param/find/value': () => found,
    'param/find/clear': () => null,
    'param/find/go': () => ({ view: 0, field: 'atkId_Bullet' }),
    'param/find/params': () => ['Bullet', 'NpcParam'],
    'param/view/search': () => null,
    'param/filter/load': () => panel,
    'param/filter/panel': () => panel,
    'param/filter/change': () => panel,
    'param/compare/projects': () => projects,
    'param/compare/load': () => projects,
    'param/compare/unload': () => null,
    'param/report/state': () => null,
    'param/report/make': () => report,
    'param/report/copy': () => null,
    'param/report/clear': () => null,
    ...more,
  })
  const view = await render(Page, { project: id, page })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  return { mock, view, sent, lists, api: projectApi(id) }
}
const tab = (view: Awaited<ReturnType<typeof setup>>['view'], name: string) => view.getByRole('tab', { name })
const button = (view: Awaited<ReturnType<typeof setup>>['view'], name: string) =>
  view.getByRole('button', { name, exact: true })

test('Enter searches for what was typed, and the results lead to their place', async () => {
  let state: FindState | null = null
  const { view, sent } = await setup(Finders, {
    'param/find/run': () => (state = found),
    'param/find/state': ({ finder }) => (finder === 'FieldValues' ? state : null),
  })
  await tab(view, 'PARAM_DataFinder_Tab_Field_Values').click()
  await view.getByText('PARAM_FieldValueFinder_Checkbox_Display_First_Match').click()
  await view.getByRole('textbox', { name: 'PARAM_FieldValueFinder_Value' }).fill('100')
  await userEvent.keyboard('{Enter}')
  await expect.element(view.getByRole('status')).toHaveTextContent('2 in 2')
  const search = { kind: 'FieldValues', text: '100', range: false, start: '', end: '', firstOnly: true }
  expect(sent('param/find/run')).toEqual([{ search, targets: [] }])

  const result = view.getByRole('option', { name: /Bullet/ })
  await expect.element(result.getByText('atkId_Bullet')).toBeVisible()
  await view.getByText('PARAM_FieldValueFinder_Checkbox_Display_Community_Name').click()
  await expect.element(result.getByText('Attack')).toBeVisible()
  // Without a community name it is the internal one
  await expect.element(view.getByRole('option', { name: /NpcParam/ }).getByText('hp')).toBeVisible()
  await result.click()
  await vi.waitFor(() => expect(sent('list/select')).toMatchObject([{ rows: { kind: 'One', id: 0 } }]))

  await result.click({ button: 'right' })
  await expect
    .element(view.getByRole('menuitem', { name: 'PARAM_FieldValueFinder_Context_Action_Copy_Row_ID' }))
    .toBeVisible()
  await view.getByRole('menuitem', { name: 'PARAM_Find_Show_Field' }).click()
  await vi.waitFor(() => expect(sent('param/view/search')).toEqual([{ view: 0, rows: null, fields: '^atkId_Bullet$' }]))
  expect(sent('param/find/go')).toEqual([{ finder: 'FieldValues', run: 5, hit: 0 }])
})

test('results that are left out and params that are missing are told', async () => {
  const state = { ...found, total: 900, listed: 2, unknown: ['Nothing'] }
  const { view } = await setup(Finders, { 'param/find/state': () => state })
  await expect.element(view.getByText('first 2')).toBeVisible()
  await expect.element(view.getByText('no Nothing')).toBeVisible()
})

test('results whose rows are deleted are told', async () => {
  let gone = 0
  const { view, mock, api } = await setup(Finders, { 'param/find/state': () => ({ ...found, gone }) })
  await expect.element(view.getByRole('status')).toHaveTextContent('2 in 2')
  await expect.element(view.getByText(/deleted/)).not.toBeInTheDocument()
  gone = 1
  const history = { editor: 'param', view: 0 }
  const changed = (kind: 'Edit' | 'Undo') =>
    mock.emit({ kind: 'doc-changed', project: api.id, version: 9, docs: [7], ids: 'All', cause: { kind, history } })
  changed('Edit')
  await expect.element(view.getByText('1 deleted')).toBeVisible()
  gone = 0
  changed('Undo')
  await expect.element(view.getByText('1 deleted')).not.toBeInTheDocument()
})

test('of a long list only the rows on screen are made', async () => {
  const rows = Array.from({ length: 3000 }, (_, id) => ({ id, cells: ['row'] }))
  const pages: [Component, string, MockHandlers][] = [
    [Finders, 'param/find', { 'param/find/state': () => ({ ...found, total: 3000, listed: 3000 }) }],
    [ModifiedFilter, 'param/filter/results', { 'param/filter/panel': () => ({ ...panel, rows: 3000 }) }],
    [Comparison, 'param/report', { 'param/report/state': () => ({ ...report, lines: 3000 }) }],
  ]
  for (const [page, source, more] of pages) {
    const { view } = await setup(page, more, { [source]: rows })
    const list = () => view.container.querySelector(`[data-list="${source}"] .kit-list`)!
    await vi.waitFor(() => expect(list().querySelectorAll('[data-index]').length).toBeGreaterThan(5))
    expect(list().querySelectorAll('[data-index]').length, source).toBeLessThan(100)
    // It scrolls by itself
    expect(list().scrollHeight, source).toBeGreaterThan(list().clientHeight * 10)
    await view.unmount()
  }
})

test('target params are picked from those there are', async () => {
  const { view, sent } = await setup(Finders)
  await view.getByRole('combobox').click()
  await view.getByRole('option', { name: 'NpcParam' }).click()
  await view.getByRole('combobox').click()
  await expect.element(view.getByRole('option', { name: 'Bullet' })).toBeVisible()
  await expect.element(view.getByRole('option', { name: 'NpcParam' })).not.toBeInTheDocument()
  await view.getByRole('option', { name: 'Bullet' }).click()
  await view.getByRole('button', { name: 'Remove Bullet' }).click()
  await view.getByRole('textbox').fill('hp')
  // The click alone leaves the field and searches
  await button(view, 'PARAM_DataFinder_Action_Search').click()
  await vi.waitFor(() =>
    expect(sent('param/find/run')).toMatchObject([{ search: { text: 'hp' }, targets: ['NpcParam'] }]),
  )
})

test('an ID has to be one, and what was typed stays while another finder is used', async () => {
  const { view, sent } = await setup(Finders)
  await tab(view, 'PARAM_DataFinder_Tab_Row_IDs').click()
  const id = view.getByRole('textbox', { name: 'PARAM_RowIdFinder_Input_Row_ID' })
  await id.fill('many')
  await userEvent.keyboard('{Enter}')
  await expect.element(view.getByText('PARAM_RowWindow_Find_Row_Invalid')).toBeVisible()
  await expect.element(button(view, 'PARAM_DataFinder_Action_Search')).toHaveAttribute('aria-disabled', 'true')
  expect(sent('param/find/run')).toEqual([])
  await id.fill('3000')
  await tab(view, 'PARAM_DataFinder_Tab_Row_ID_Sets').click()
  await tab(view, 'PARAM_DataFinder_Tab_Row_IDs').click()
  await expect.element(id).toHaveValue('3000')
  await button(view, 'PARAM_DataFinder_Action_Search').click()
  await vi.waitFor(() =>
    expect(sent('param/find/run')).toEqual([{ search: { kind: 'RowIds', id: 3000, index: null }, targets: [] }]),
  )
  await button(view, 'PARAM_DataFinder_Action_Clear').click()
  await expect.element(id).toHaveValue('-1')
  expect(sent('param/find/clear')).toEqual([{ finder: 'RowIds' }])
})

test('a search can be cancelled, and says why it failed', async () => {
  let fail = (_: unknown) => {}
  const { view } = await setup(Finders, {
    'param/find/run': (_, { progress }) => {
      progress(0.5, 'Bullet')
      return new Promise((_, reject) => (fail = reject))
    },
  })
  await button(view, 'PARAM_DataFinder_Action_Search').click()
  await expect.element(view.getByRole('progressbar')).toHaveAttribute('aria-valuenow', '50')
  await expect.element(view.getByText('Bullet')).toBeVisible()
  await button(view, 'INTERFACE_Message_Box_Cancel').click()
  await expect.element(view.getByRole('progressbar')).not.toBeInTheDocument()
  await expect.element(view.getByRole('alert')).not.toBeInTheDocument()

  await button(view, 'PARAM_DataFinder_Action_Search').click()
  await expect.element(view.getByRole('progressbar')).toBeVisible()
  fail(new ApiError({ code: 'Invalid', message: 'nothing given', details: null }))
  await expect.element(view.getByRole('alert').getByText('nothing given')).toBeVisible()
})

test('a search for references shows itself in the finder of field values', async () => {
  let state: FindState | null = null
  const { view, sent, api } = await setup(Finders, {
    'param/find/value': () => (state = found),
    'param/find/state': () => state,
  })
  // The rest is as the user has set it
  Object.assign(keptOf(api).forms.FieldValues, { range: true, start: '5', firstOnly: true, targets: ['Bullet'] })
  findValue(api, '100')
  await expect.element(view.getByRole('textbox', { name: 'PARAM_FieldValueFinder_Value' })).toHaveValue('100')
  await expect.element(view.getByRole('status')).toHaveTextContent('2 in 2')
  expect(sent('param/find/value')).toEqual([{ value: '100', firstOnly: true, targets: ['Bullet'] }])
  const form = { range: false, start: '5', firstOnly: true, targets: ['Bullet'] }
  expect(keptOf(api).forms.FieldValues).toMatchObject(form)
})

test('a rule is changed when its field is left, and shows why it failed', async () => {
  const { view, sent } = await setup(ModifiedFilter)
  await expect.element(view.getByText('nothing in 1: no field x')).toBeVisible()
  const first = view.getByRole('group', { name: 'Rule 1' })
  await first.getByRole('textbox', { name: 'PARAM_ModifiedFilter_Row_Selector' }).fill('id 5')
  expect(sent('param/filter/change')).toEqual([])
  await view.getByRole('group', { name: 'Rule 2' }).getByRole('textbox').first().click()
  await vi.waitFor(() =>
    expect(sent('param/filter/change')).toEqual([{ change: { kind: 'Edit', rule: 21, rows: 'id 5' } }]),
  )
  await first.getByRole('button', { name: 'PARAM_ModifiedFilter_Rule_Move_Down_TT' }).click()
  await vi.waitFor(() =>
    expect(sent('param/filter/change').at(-1)).toEqual({ change: { kind: 'Move', rule: 21, up: false } }),
  )
  await expect
    .element(first.getByRole('button', { name: 'PARAM_ModifiedFilter_Rule_Move_Up_TT' }))
    .toHaveAttribute('aria-disabled', 'true')
})

test('a rule can build both selectors without offering itself as a row filter', async () => {
  const rows = help.filters.find((entry) => entry.name === 'modified' && entry.kind === 'Rows')!
  const { view, sent } = await setup(ModifiedFilter, {
    'param/mass-edit/help': () => ({ ...help, filters: [...help.filters, { ...rows, name: 'modifiedfilter' }] }),
  })
  const first = view.getByRole('group', { name: 'Rule 1' })
  const menu = page.getByRole('dialog')
  await first.getByRole('button', { name: 'PARAM_MassEdit_AutoFill_Select_Params' }).click()
  await menu.getByRole('button', { name: 'modified', exact: true }).click()
  await vi.waitFor(() =>
    expect(sent('param/filter/change')).toEqual([{ change: { kind: 'Edit', rule: 21, params: 'modified' } }]),
  )
  await first.getByRole('button', { name: 'PARAM_MassEdit_AutoFill_Select_Rows' }).click()
  await menu.getByRole('textbox', { name: 'id: row id' }).fill('101')
  await expect.element(menu.getByRole('button', { name: 'modifiedfilter' })).not.toBeInTheDocument()
  await menu.getByRole('button', { name: 'id', exact: true }).click()
  await vi.waitFor(() =>
    expect(sent('param/filter/change').at(-1)).toEqual({ change: { kind: 'Edit', rule: 21, rows: 'id 101' } }),
  )
})

test('all rules are only removed after a question', async () => {
  const { view, sent } = await setup(ModifiedFilter)
  await button(view, 'PARAM_ModifiedFilter_Clear_Rules').click()
  await view.getByRole('button', { name: 'INTERFACE_Message_Box_Cancel' }).click()
  expect(sent('param/filter/change')).toEqual([])
  await button(view, 'PARAM_ModifiedFilter_Clear_Rules').click()
  await view.getByRole('dialog').getByRole('button', { name: 'PARAM_ModifiedFilter_Clear_Rules' }).click()
  await vi.waitFor(() => expect(sent('param/filter/change')).toEqual([{ change: { kind: 'Clear' } }]))
})

test('the results open by param, and are others when the rules are', async () => {
  let round = 1
  const { view, sent, mock, api } = await setup(ModifiedFilter, {
    'param/filter/panel': () => ({ ...panel, round }),
  })
  await expect.element(view.getByRole('status')).toHaveTextContent('3 rows in 1')
  const row = view.getByRole('treeitem', { name: /Bullet/ })
  await expect.element(row).toBeVisible()
  ;(row.element().querySelector('[data-twisty]') as HTMLElement).dispatchEvent(
    new PointerEvent('pointerdown', { bubbles: true }),
  )
  await vi.waitFor(() => expect(sent('list/refresh').at(-1)).toMatchObject({ args: { open: [7], round: 1 } }))
  expect(sent('list/select')).toEqual([])
  // A search in a view changes nothing here, a rule does
  const filter = { kind: 'view-changed', project: api.id, editor: 'param', view: 0, change: 'Filter' } as const
  const before = sent('list/refresh').length
  mock.emit(filter)
  await vi.waitFor(() => expect(sent('param/filter/panel').length).toBeGreaterThan(1))
  expect(sent('list/refresh')).toHaveLength(before)
  round = 2
  mock.emit(filter)
  await vi.waitFor(() => expect(sent('list/refresh').at(-1)).toMatchObject({ args: { open: [7], round: 2 } }))
})

test('a change that another program was faster than says so', async () => {
  const { view } = await setup(ModifiedFilter, {
    'param/filter/change': () => {
      throw new ApiError({ code: 'Refused', message: 'read again', details: null })
    },
  })
  await button(view, 'PARAM_ModifiedFilter_Add_Rule').click()
  await expect.element(view.getByRole('alert').filter({ hasText: 'read again' })).toBeVisible()
})

test('a report is against the game or another project, and is copied by Rust', async () => {
  let made: ReportState | null = null
  const { view, sent } = await setup(Comparison, {
    'param/report/make': () => (made = report),
    'param/report/state': () => made,
  })
  await expect.element(view.getByText('PARAM_ComparisonReport_Primary_Bank_Version')).toBeVisible()
  await expect
    .element(button(view, 'PARAM_ComparisonReport_Action_Copy_Report'))
    .toHaveAttribute('aria-disabled', 'true')
  await view.getByText('PARAM_Comparison_Checkbox_Comparison_Row_Name_Import').click()
  await button(view, 'PARAM_ComparisonReport_Action_Generate_Report').click()
  await expect.element(view.getByRole('status')).toHaveTextContent('1 of 4 from Vanilla')
  // The spaces in front stay
  await expect.element(view.getByRole('option', { name: /hp/ })).toBeVisible()
  expect(view.getByRole('option', { name: /hp/ }).element().textContent).toContain('\u00a0\u00a0\u00a0\u00a0[hp]')
  await view.getByRole('combobox', { name: /Project_to_Compare/ }).click()
  await view.getByRole('option', { name: 'More' }).click()
  await button(view, 'PARAM_ComparisonReport_Action_Generate_Report').click()
  const asked = { importOwnNames: false, importOtherNames: true, targets: [] }
  await vi.waitFor(() =>
    expect(sent('param/report/make')).toEqual([
      { ...asked, against: null },
      { ...asked, against: 'more' },
    ]),
  )
  await button(view, 'PARAM_ComparisonReport_Action_Copy_Report').click()
  await vi.waitFor(() => expect(sent('param/report/copy')).toHaveLength(1))
})

test('other projects are loaded and unloaded, and the page follows', async () => {
  let now = projects
  const { view, sent, mock, api } = await setup(Comparison, { 'param/compare/projects': () => now })
  await tab(view, 'PARAM_Comparison_Tab_Param_Compare').click()
  const loaded = view.getByRole('list', { name: 'PARAM_Comparison_Header_Loaded_Projects' })
  await loaded.getByRole('button').click()
  await vi.waitFor(() => expect(sent('param/compare/unload')).toEqual([{ name: 'Other' }]))
  now = { ...projects, loaded: [] }
  mock.emit({ kind: 'view-changed', project: api.id, editor: 'param', view: 0, change: 'Filter' })
  await expect.element(view.getByText('PARAM_Compare_None_Loaded')).toBeVisible()
  await button(view, 'PARAM_Compare_Load').click()
  await vi.waitFor(() => expect(sent('param/compare/load')).toEqual([{ guid: 'more' }]))
})

test('several projects are loaded at once', async () => {
  const ends = new Map<string, () => void>()
  const { view, sent, mock, api } = await setup(Comparison, {
    'param/compare/load': ({ guid }, { progress }) => {
      progress(0.5, guid)
      return new Promise((resolve, reject) => {
        const failure = new ApiError({ code: 'NotFound', message: `no ${guid}`, details: null })
        ends.set(guid, () => (guid === 'other' ? resolve(projects) : reject(failure)))
      })
    },
  })
  await tab(view, 'PARAM_Comparison_Tab_Param_Compare').click()
  // From the menu, whose entries are there while a project is loading
  void loadOther(api, 'other')
  void loadOther(api, 'more')
  void loadOther(api, 'more')
  await vi.waitFor(() => expect(sent('param/compare/load')).toEqual([{ guid: 'other' }, { guid: 'more' }]))
  await expect.element(view.getByRole('progressbar').nth(1)).toBeVisible()
  const load = button(view, 'PARAM_Compare_Load')
  await expect.element(load).toHaveAttribute('aria-disabled', 'true')
  ends.get('other')!()
  await expect.element(view.getByRole('progressbar').nth(1)).not.toBeInTheDocument()
  await expect.element(view.getByRole('progressbar')).toBeVisible()
  ends.get('more')!()
  await expect.element(view.getByRole('alert').getByText('no more')).toBeVisible()
  await expect.element(load).not.toHaveAttribute('aria-disabled', 'true')
  expect(mock.calls.filter((call) => call.name === 'task/cancel')).toEqual([])
  // The next one takes the error away
  void loadOther(api, 'other')
  await expect.element(view.getByRole('alert')).not.toBeInTheDocument()
})

test('the row and the field that others are compared with can be cleared', async () => {
  const rows = { param: 7, paramName: 'Bullet', compareRow: { row: 1, id: 5, name: 'Arrow' }, compareField: 'hp' }
  const { view, sent } = await setup(Comparison, {
    'param/rows/panel': () => ({ ...rows, docs: [7] }) as never,
    'param/rows/compare': () => null,
    'param/fields/compare': () => null,
  })
  await tab(view, 'PARAM_Comparison_Tab_Row_Compare').click()
  await expect.element(view.getByText('5 Arrow')).toBeVisible()
  await button(view, 'PARAM_Comparison_Action_Clear_Row_Compare').click()
  await vi.waitFor(() => expect(sent('param/rows/compare')).toEqual([{ view: 0, row: null }]))
  await tab(view, 'PARAM_Comparison_Tab_Field_Compare').click()
  await expect.element(view.getByText('hp')).toBeVisible()
  await button(view, 'PARAM_Comparison_Action_Clear_Field_Compare').click()
  await vi.waitFor(() => expect(sent('param/fields/compare')).toEqual([{ view: 0, param: 'Bullet', path: null }]))
})

test('the menu loads one project and unloads others', async () => {
  const { sent, api } = await setup(Comparison)
  const labels = (items: MenuItem[] | undefined) => (items ?? []).filter(isAction).map((item) => item.label)
  const find = (items: MenuItem[] | undefined, label: string) =>
    (items ?? []).filter(isAction).find((item) => item.label === label)
  const menu = () => find([comparisonMenu(api, 0)], 'PARAM_Tools_Header_Data_Comparison')!
  const params = () => find(menu().items, 'PARAM_Comparison_Menu_Header_Param_Compare')!
  await vi.waitFor(() => {
    const select = find(params().items, 'PARAM_Comparison_Menu_Header_Select_Project')!
    expect(labels(select.items)).toEqual(['Other', 'More'])
  })
  find(find(params().items, 'PARAM_Comparison_Menu_Header_Select_Project')!.items, 'More')!.onselect!()
  await vi.waitFor(() => expect(sent('param/compare/load')).toEqual([{ guid: 'more' }]))
  find(params().items, 'PARAM_Comparison_Menu_Clear_All')!.onselect!()
  await vi.waitFor(() => expect(sent('param/compare/unload')).toEqual([{ name: null }]))
})

test('rows on screen are asked for together, and a conflict comes before the filter', async () => {
  const row = (id: number, vanilla: ListRow['vanilla'] = 'Modified'): ListRow => ({
    id,
    cells: [`row ${id}`],
    vanilla,
    depth: 0,
    open: null,
    heading: false,
    selected: false,
    active: false,
  })
  const marks: FilterMarks = {
    round: 1,
    rows: [
      { row: 1, filter: true, others: null },
      { row: 2, filter: true, others: 'Conflict' },
      { row: 3, filter: false, others: 'Changed' },
    ],
    params: [],
  }
  const mock = mockBackend({ 'param/filter/load': () => panel, 'param/filter/marks': () => marks })
  const id = ++project
  const rows = [row(1), row(2), row(3, 'None'), row(4)]
  const view = await render(Page, { project: id, rows })
  const color = (id: number) => (view.getByText(`row ${id}`).element() as HTMLElement).style.color
  await vi.waitFor(() => expect(color(1)).toBe('var(--ImGui_ModifiedFilter_Text)'))
  expect(color(2)).toBe('var(--ImGui_AuxConflict_Text)')
  expect(color(3)).toBe('var(--ImGui_AuxAdded_Text)')
  expect(color(4)).toBe('')
  const asked = () => mock.calls.filter((call) => call.name === 'param/filter/marks').map((call) => call.args)
  expect(asked()).toEqual([{ param: 7, rows: [1, 2, 3, 4], params: [] }])
  expect(mock.calls.filter((call) => call.name === 'param/filter/load')).toHaveLength(1)

  // Another row comes and one goes
  await view.rerender({ rows: [...rows.slice(1), row(5)] })
  await vi.waitFor(() => expect(asked().at(-1)).toEqual({ param: 7, rows: [2, 3, 4, 5], params: [] }))
  marks.rows = []
  mock.emit({ kind: 'view-changed', project: id, editor: 'param', view: 0, change: 'Filter' })
  await vi.waitFor(() => expect(color(2)).toBe(''))
})

test('what a form asks for', () => {
  const form = { ...newForm(), text: 'a b', id: '12', index: '3', start: '1', end: '2' }
  expect(searchOf('RowIds', form)).toEqual({ kind: 'RowIds', id: 12, index: 3 })
  expect(searchOf('RowNames', { ...form, index: '-1' })).toEqual({ kind: 'RowNames', text: 'a b', index: null })
  expect(searchOf('RowIds', { ...form, id: '3000000000' })).toBeUndefined()
  expect(searchOf('IdSets', form)).toEqual({ kind: 'IdSets', text: 'a b' })
  expect(['-1', '0', '-2', 'x', '1.5'].map(rowIndex)).toEqual([null, 0, undefined, undefined, undefined])
  expect(termOf(searchOf('FieldValues', { ...form, range: true })!)).toBe('1 -> 2')
  expect(termOf(searchOf('RowIds', form)!)).toBe('12 (PARAM_RowIdFinder_Input_Row_Index: 3)')
  expect(onlyField('pad[4] x')).toBe('^pad\\[4\\]\\sx$')
})
