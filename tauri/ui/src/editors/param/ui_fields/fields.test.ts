import { expect, test, vi } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import type { Widget } from '$lib/api'
import { mockBackend } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeProps, refusal, type FakeRow } from '$lib/props/testing'
import type { FieldsPanel } from '../../../bindings/ed-param/ui_fields'
import { draftOf } from '../data_transfer/state.svelte'
import { pageOf } from '../ui_mass_edit/state.svelte'
import { help } from '../ui_mass_edit/testing'
import Panel from './Panel.test.svelte'

setTexts({})
const number: Widget = { kind: 'Number', step: null }
const text: Widget = { kind: 'Text', multiline: false }
const group: Widget = { kind: 'Group' }

const fields = (): FakeRow[] => [
  { path: 'Name', widget: text, value: ['Kusabimaru'] },
  { path: 'ID', widget: number, value: ['1000'] },
  { path: '-', widget: group, label: '' },
  { path: 'weight', widget: number, value: ['2.5'] },
  { path: 'pad 1', widget: number, value: ['0'] },
]

async function setup(change: Partial<FieldsPanel> = {}, view = 0) {
  const fake = fakeProps({ 1: fields(), 2: fields() })
  const panel: FieldsPanel = {
    target: { source: 'param/row', objects: [1], view },
    param: 'EquipParamWeapon',
    doc: 7,
    reveal: null,
    isStay: false,
    search: '',
    searchError: null,
    found: 2,
    total: 2,
    notice: null,
    pins: [],
    resettable: 1,
    compareField: null,
    version: 1,
    docs: [7],
    ...change,
  }
  const settings: Record<string, unknown> = { ParamEditor_FieldNameMode: 3, Param_ShowVanillaColumn: true }
  const mock = mockBackend({
    ...fake.handlers,
    'param/fields/panel': () => panel,
    'param/view/search': ({ param, fields }) => {
      if (param !== undefined && param !== panel.doc) return null
      if (fields !== null) panel.search = fields
      changed()
      return null
    },
    'param/fields/search-stay': () => null,
    'param/fields/pin': () => null,
    'param/fields/reset': () => null,
    'param/fields/compare': () => null,
    'param/references/graph': () => null,
    'param/references/distribution': ({ field }) => ({ field, values: [], version: 1, docs: [7] }),
    'settings/get': () => settings,
    'settings/set': ({ values }) => {
      Object.assign(settings, values)
      mock.emit({ kind: 'settings-changed', keys: Object.keys(values) })
      return null
    },
  })
  const changed = () => mock.emit({ kind: 'view-changed', project: 1, editor: 'param', view, change: 'Filter' })
  fake.changed(mock)
  const page = await render(Panel, { view })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  return {
    fake,
    mock,
    page,
    panel,
    changed,
    sent,
    field: (name: string) => page.getByRole('textbox', { name, exact: true }),
  }
}

test('an edit goes to the one history of the editor, from any view', async () => {
  const { field, fake } = await setup({}, 2)
  await field('weight').fill('3')
  await userEvent.keyboard('{Tab}')
  await vi.waitFor(() => expect(fake.sent).toHaveLength(1))
  expect(fake.sent[0]).toMatchObject({
    history: { editor: 'param', view: 0 },
    edit: { kind: 'Set', path: 'weight', text: ['3'] },
  })
  await field('weight').fill('9')
  await userEvent.keyboard('{Escape}')
  await expect.element(field('weight')).toHaveValue('3')
  expect(fake.sent).toHaveLength(1)
})

test('a refused value says why and is kept', async () => {
  const { page, field, fake } = await setup()
  fake.check = () => {
    throw refusal('not a number')
  }
  await field('weight').fill('x')
  await userEvent.keyboard('{Enter}')
  await expect.element(page.getByText('not a number')).toBeVisible()
  await expect.element(field('weight')).toHaveValue('x')
})

test('what is typed reaches its row when another one is shown', async () => {
  const { field, fake, panel, changed } = await setup()
  await field('weight').fill('7')
  panel.target = { source: 'param/row', objects: [2], view: 0 }
  changed()
  await new Promise((resolve) => setTimeout(resolve, 100))
  await userEvent.keyboard('{Tab}')
  await vi.waitFor(() => expect(fake.sent.map(({ objects }) => objects)).toEqual([[1]]))
})

test('without a row there is a hint, and what was typed is not lost', async () => {
  const { page, field, fake, panel, changed } = await setup()
  await field('weight').fill('7')
  panel.target = null
  changed()
  await expect.element(page.getByText('PARAM_FieldWindow_SelectRow_Hint')).toBeVisible()
  expect(fake.sent.map(({ objects, edit }) => [objects, edit])).toEqual([
    [[1], { kind: 'Set', path: 'weight', text: ['7'] }],
  ])
})

test('switching documents discards the draft search for the previous one', async () => {
  const { page, sent, panel, changed } = await setup()
  const search = page.getByRole('textbox', { name: 'PARAM_FieldWindow_Search_Label' })
  // Issue both events in the same turn, even on a slow browser.
  const input = search.element() as HTMLInputElement
  input.value = 'wei'
  input.dispatchEvent(new Event('input', { bubbles: true }))
  panel.doc = 9
  panel.param = 'NpcParam'
  panel.search = 'hp'
  changed()
  await expect.element(search).toHaveValue('hp')
  await search.fill('guard')
  await vi.waitFor(() => expect(sent('param/view/search').at(-1)).toMatchObject({ param: 9, fields: 'guard' }))
  expect(sent('param/view/search')).not.toContainEqual(expect.objectContaining({ param: 9, fields: 'wei' }))
})

test('a finder jump waits for the right row before scrolling its fields', async () => {
  const { field, fake, panel, changed } = await setup()
  await expect.element(field('weight')).toBeVisible()
  fake.objects[2] = Array.from({ length: 200 }, (_, i) => ({ path: `field${i}`, widget: number, value: [String(i)] }))
  panel.target = { source: 'param/row', objects: [2], view: 0 }
  panel.reveal = { request: 1, path: 'field191', group: null }
  changed()
  await expect.element(field('field191')).toHaveValue('191')
  panel.reveal = { request: 2, path: 'field1', group: null }
  changed()
  await expect.element(field('field1')).toHaveValue('1')
})

test('a field can be set as the target of row name manipulation', async () => {
  const { page } = await setup()
  await page.getByRole('rowheader', { name: 'weight' }).click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'PARAM_FieldWindow_Context_Comparison_Name_Manipulation' }).click()
  await page.getByRole('menuitem', { name: 'PARAM_FieldWindow_Context_Action_Set_Target_Field' }).click()
  expect(draftOf(1).names.target).toBe('weight')
  expect(draftOf(1).names.edit).toBe('inherit')
})

test('the search', async () => {
  const { page, sent, panel, changed } = await setup()
  const search = page.getByRole('textbox', { name: 'PARAM_FieldWindow_Search_Label' })
  await search.fill('wei')
  await vi.waitFor(() => expect(sent('param/view/search')).toEqual([{ view: 0, param: 7, rows: null, fields: 'wei' }]))
  await expect.element(page.getByRole('status')).toBeVisible()
  panel.searchError = 'bad pattern'
  changed()
  await expect.element(page.getByRole('alert')).toHaveTextContent('PARAM_SE_Error_Search_Header bad pattern')
  await page.getByRole('button', { name: 'PARAM_FieldWindow_CogMenu_Filter_By_Modified' }).click()
  await vi.waitFor(() => expect(panel.search).toBe('modified'))
  await expect
    .element(page.getByRole('button', { name: 'PARAM_FieldWindow_CogMenu_Filter_By_Modified' }))
    .toHaveAttribute('aria-pressed', 'true')
  await page.getByRole('button', { name: 'PARAM_FieldWindow_CogMenu_Filter_By_Modified' }).click()
  await vi.waitFor(() => expect(panel.search).toBe(''))
})

test('the menu of a field', async () => {
  const { page, sent } = await setup({ pins: ['pad 1', 'weight'] })
  const open = async (name: string, header: string, item: string) => {
    await page.getByRole('rowheader', { name, exact: true }).click({ button: 'right' })
    await page.getByRole('menuitem', { name: `PARAM_FieldWindow_Context_${header}` }).click()
    await page.getByRole('menuitem', { name: `PARAM_FieldWindow_Context_Action_${item}`, exact: true }).click()
  }
  const param = 'EquipParamWeapon'
  await open('pad 1', 'Search_Header', 'Add_to_Searchbar')
  await vi.waitFor(() =>
    expect(sent('param/view/search')).toEqual([{ view: 0, param: 7, rows: 'prop pad\\s1 ', fields: null }]),
  )
  await open('weight', 'Pin_Header', 'Pin_Up')
  await vi.waitFor(() => expect(sent('param/fields/pin')).toEqual([{ param, change: { kind: 'Up', field: 'weight' } }]))
  await open('weight', 'Value_Header', 'Reset_to_Vanilla_Count')
  await vi.waitFor(() => expect(sent('param/fields/reset')).toEqual([{ view: 0, param, path: 'weight' }]))
  await open('weight', 'Comparison_Header', 'Set_Compare_Field')
  await vi.waitFor(() => expect(sent('param/fields/compare')).toEqual([{ view: 0, param, path: 'weight' }]))
})

test('how often each value is there', async () => {
  const { page, sent, mock } = await setup()
  const header = page.getByRole('menuitem', { name: 'PARAM_FieldWindow_Context_Value_Header' })
  const open = async (field = 'weight') => {
    await page.getByRole('rowheader', { name: field, exact: true }).click({ button: 'right' })
    await header.click()
  }
  const reset = page.getByRole('menuitem', { name: 'PARAM_FieldWindow_Context_Action_Reset_to_Vanilla_Count' })
  const item = page.getByRole('menuitem', { name: 'PARAM_FieldWindow_Context_Action_View_Value_Distribution' })
  await open()
  await item.click()
  await expect.element(page.getByRole('dialog')).toBeVisible()
  expect(sent('param/references/distribution')).toEqual([{ view: 0, field: 'weight' }])
  await userEvent.keyboard('{Escape}')
  await expect.element(page.getByRole('dialog')).not.toBeInTheDocument()

  // Also of the names and IDs, which can't be reset
  await open('ID')
  expect(reset.query()).toBeNull()
  await item.click()
  await vi.waitFor(() => expect(sent('param/references/distribution')).toContainEqual({ view: 0, field: 'ID' }))
  await expect.element(page.getByRole('dialog')).toBeVisible()
  await userEvent.keyboard('{Escape}')
  await expect.element(page.getByRole('dialog')).not.toBeInTheDocument()

  const key = 'ParamEditor_Field_Context_Display_Field_Value_Distribution'
  mock.use({ 'settings/get': () => ({ [key]: false }) })
  mock.emit({ kind: 'settings-changed', keys: [key] })
  await vi.waitFor(async () => {
    await open()
    expect(item.query()).toBeNull()
  })
  await userEvent.keyboard('{Escape}{Escape}')
  await page.getByRole('rowheader', { name: 'ID', exact: true }).click({ button: 'right' })
  await expect.element(page.getByRole('menuitem').first()).toBeVisible()
  expect(header.query()).toBeNull()
})

test('the menu of a field leads to the command palette', async () => {
  const { page, mock } = await setup()
  mock.use({ 'param/mass-edit/help': () => help })
  const open = async (name: string, item: string) => {
    await page.getByRole('rowheader', { name, exact: true }).click({ button: 'right' })
    await page.getByRole('menuitem', { name: 'PARAM_FieldWindow_Context_MassEdit_Header' }).click()
    await page.getByRole('menuitem', { name: `PARAM_FieldWindow_Context_${item}`, exact: true }).click()
  }
  const popup = screen.getByRole('dialog', { name: 'PARAM_MassEdit_Header' })
  const input = popup.getByRole('textbox', { name: 'PARAM_MassEdit_Menu_Input' })
  await open('pad 1', 'Action_Add_to_Palette')
  expect(pageOf(1, 0).input).toBe('selection: pad\\s1: ')
  await expect.element(popup).not.toBeInTheDocument()
  await open('ID', 'Action_View_Command_Palette')
  await expect.element(input).toHaveValue('selection: ID: ')
  await expect.element(input).toHaveFocus()
  await userEvent.keyboard('{Escape}{Escape}')
  await open('weight', 'AutoFill_Header')
  await popup.getByRole('textbox', { name: '=: new value' }).fill('5')
  await popup.getByRole('button', { name: '=', exact: true }).click()
  await expect.element(input).toHaveValue('selection: weight: = 5;')
  await userEvent.keyboard('{Escape}{Escape}')
  await expect.element(popup).not.toBeInTheDocument()
})

test('a stay param has its own search and no pins', async () => {
  const { page, sent } = await setup({ isStay: true, target: { source: 'param/stay', objects: [1], view: 0 } })
  await page.getByRole('textbox', { name: 'PARAM_FieldWindow_Search_Label' }).fill('wei')
  await vi.waitFor(() => expect(sent('param/fields/search-stay')).toEqual([{ view: 0, param: 7, text: 'wei' }]))
  expect(page.getByRole('button', { name: 'PARAM_FieldWindow_CogMenu_Filter_By_Modified' }).query()).toBeNull()
  expect(page.getByRole('button', { name: 'PARAM_MassEdit_AutoFill_Select_Fields' }).query()).toBeNull()
  await page.getByRole('rowheader', { name: 'weight', exact: true }).click({ button: 'right' })
  await expect.element(page.getByRole('menuitem').first()).toBeVisible()
  expect(page.getByRole('menuitem', { name: 'PARAM_FieldWindow_Context_Pin_Header' }).query()).toBeNull()
})

test('the options are settings', async () => {
  const { page, sent } = await setup()
  await page.getByRole('button', { name: 'PARAM_FieldWindow_Options' }).click()
  await page.getByRole('menuitem', { name: 'PARAM_FieldWindow_CogMenu_Name_Display' }).click()
  await page.getByText('PARAM_FieldWindow_CogMenu_Name_Display_Internal', { exact: true }).click()
  await vi.waitFor(() => expect(sent('settings/set')).toEqual([{ values: { ParamEditor_FieldNameMode: 0 } }]))
})

test('the autofill menu writes the search', async () => {
  const { page, mock, panel } = await setup()
  mock.use({ 'param/mass-edit/help': () => help })
  await page.getByRole('button', { name: 'PARAM_MassEdit_AutoFill_Select_Fields' }).click()
  await page.getByRole('textbox', { name: 'prop: field', exact: true }).fill('weight')
  await page.getByRole('textbox', { name: 'prop: value', exact: true }).fill('2.5')
  await page.getByRole('button', { name: 'prop', exact: true }).click()
  await vi.waitFor(() => expect(panel.search).toBe('prop weight 2.5'))
})
