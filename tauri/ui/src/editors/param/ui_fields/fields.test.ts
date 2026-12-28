import { expect, test, vi } from 'vitest'
import { page as screen, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import type { Widget } from '$lib/api'
import { mockBackend } from '$lib/api/mock'
import { setLook, setTexts } from '$lib/kit'
import { fakeProps, refusal, type FakeRow } from '$lib/props/testing'
import type { FieldsPanel } from '../../../bindings/ed-param/ui_fields'
import { draftOf } from '../data_transfer/state.svelte'
import { pageOf } from '../ui_mass_edit/state.svelte'
import { help } from '../ui_mass_edit/testing'
import Panel from './Panel.test.svelte'

setTexts({ PARAM_FieldInformation_Range: '{0} to {1}' })
const number: Widget = { kind: 'Number', step: null }
const text: Widget = { kind: 'Text', multiline: false }
const group: Widget = { kind: 'Group' }

const fields = (): FakeRow[] => [
  { path: 'Name', widget: text, value: ['Kusabimaru'] },
  { path: 'ID', widget: number, value: ['1000'] },
  { path: '-', widget: group, label: '' },
  { path: 'weight', widget: number, value: ['2.5'], help: 'The weight of this weapon.' },
  { path: 'pad 1', widget: number, value: ['0'] },
]

async function setup(change: Partial<FieldsPanel> = {}, view = 0, rows = fields()) {
  const fake = fakeProps({ 1: rows, 2: fields() })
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
    'param/fields/information': () => ({
      name: 'weight / Weight',
      description: 'How much it weighs',
      attributes: { kind: 'UInt16', range: ['0', '65535'], bits: null, length: null },
    }),
    'platform/write-clipboard': () => null,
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
    settings,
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

test('the information menu distinguishes a name from its value and copies the internal name', async () => {
  const { page, field, sent } = await setup()
  const info = page.getByRole('menuitem', { name: 'PARAM_FieldWindow_Context_Info_Header' })
  const heading = page.getByRole('rowheader', { name: 'weight', exact: true })
  await heading.click({ button: 'right' })
  expect(sent('param/fields/information')).toHaveLength(0)
  await info.click()
  await expect.element(page.getByText('weight / Weight')).toBeVisible()
  await expect.element(page.getByText('How much it weighs')).toBeVisible()
  expect(sent('param/fields/information')).toEqual([{ row: 1, path: 'weight' }])
  await page.getByRole('menuitem', { name: 'PARAM_FieldWindow_Context_Action_Copy_Field_Name' }).click()
  await vi.waitFor(() => expect(sent('platform/write-clipboard')).toEqual(['weight']))
  await field('weight').click({ button: 'right' })
  await info.click()
  await expect.element(page.getByText('UInt16')).toBeVisible()
  await expect.element(page.getByText('0 to 65535')).toBeVisible()
  await expect.element(page.getByText('How much it weighs')).not.toBeInTheDocument()
})

test('a real field named ID gets its own information and copies the unsuffixed name', async () => {
  const { page, sent } = await setup({}, 0, [...fields(), { path: 'ID#2', name: 'ID', widget: number, value: ['1'] }])
  await page.getByRole('rowheader', { name: 'ID#2', exact: true }).click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'PARAM_FieldWindow_Context_Info_Header' }).click()
  await vi.waitFor(() => expect(sent('param/fields/information')).toEqual([{ row: 1, path: 'ID#2' }]))
  await page.getByRole('menuitem', { name: 'PARAM_FieldWindow_Context_Action_Copy_Field_Name' }).click()
  await vi.waitFor(() => expect(sent('platform/write-clipboard')).toEqual(['ID']))
})

test('the click setting offers help on the icon only for fields with a description', async () => {
  const { page, settings, mock } = await setup()
  const icon = page.getByRole('button', { name: 'EDITOR_Help_Button_TT' })
  const change = (mode: number) => {
    settings.ParamEditor_Field_List_Tooltip_Mode = mode
    mock.emit({ kind: 'settings-changed', keys: ['ParamEditor_Field_List_Tooltip_Mode'] })
  }
  await expect.element(page.getByText('weight', { exact: true })).toBeVisible()
  await expect.element(icon).not.toBeInTheDocument()
  change(0)
  await icon.click()
  await expect
    .element(page.getByRole('dialog', { name: 'weight' }))
    .toHaveTextContent('weight The weight of this weapon.')
  change(1)
  await expect.element(icon).not.toBeInTheDocument()
  await expect.element(page.getByRole('dialog', { name: 'weight' })).not.toBeInTheDocument()
})

test('turning off vanilla highlighting keeps the ability to revert', async () => {
  const { fake, mock, field, page } = await setup()
  const weight = fake.objects[1]!.find((row) => row.path === 'weight')!
  weight.cells = [{ text: ['2.5'], differs: true }]
  fake.changed(mock)
  const mark = () => field('weight').element().closest('[role="cell"]')?.getAttribute('data-mark')
  await vi.waitFor(() => expect(mark()).toBe('modified'))
  try {
    setLook({ Interface_Vanilla_Highlight: false })
    await vi.waitFor(() => expect(mark()).toBeNull())
    await field('weight').click({ button: 'right' })
    await expect.element(page.getByRole('menuitem', { name: 'PROPS_Revert' })).toBeVisible()
  } finally {
    setLook({ Interface_Vanilla_Highlight: true })
  }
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
