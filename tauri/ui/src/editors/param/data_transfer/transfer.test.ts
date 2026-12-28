import { expect, test, vi } from 'vitest'
import { page, userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { ApiError, projectApi } from '$lib/api'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts, type MenuItem } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import { shortcuts } from '$lib/shell/define'
import type { CsvPanel, NamesPanel, TransferReport } from '../../../bindings/ed-param/data_transfer'
import type { GeneratedNames } from '../../../bindings/ed-tools/row_names'
import ExportDialog from './ExportDialog.svelte'
import ImportDialog from './ImportDialog.svelte'
import { followLink } from './links'
import type { Live } from './live.svelte'
import { nameItems, toolsMenu, type TransferActions } from './menus'
import NamesDialog from './NamesDialog.svelte'
import Panel from './Panel.test.svelte'
import { draftOf, Job, SHOWN_BYTES } from './state.svelte'

setTexts({
  PARAM_DataTransfer_Output_Size: '{0}: {1} rows, {2}',
  PARAM_DataTransfer_Files_Left_Out: 'Left out: {0}',
  PARAM_RowNames_Language_Names: '{0} Names',
  PARAM_RowNameGen_Preview_Summary: '{0} names in {1} params',
})

const csvPanel: CsvPanel = {
  param: 7,
  paramName: 'NpcParam',
  rows: 3,
  modified: 1,
  selected: 2,
  fields: [
    { path: 'hp', label: 'Health' },
    { path: 'mp', label: 'mp' },
  ],
  version: 1,
  docs: [7],
}
const namesPanel: NamesPanel = {
  param: 7,
  paramName: 'NpcParam',
  selected: 2,
  languages: [
    { name: 'English', label: 'English' },
    { name: 'Japanese', label: 'Japanisch' },
  ],
  aliasFields: [{ path: 'sfxId', label: 'Particle' }],
  rowFields: [{ path: 'spEffect', label: 'Status effect' }],
  textFields: [{ path: 'msgId', label: 'Message' }],
  rowTexts: true,
  version: 1,
  docs: [7],
}
const done = (change: Partial<TransferReport> = {}): TransferReport => ({
  message: 'done',
  notes: [],
  files: [],
  changed: 1,
  added: 0,
  ...change,
})

let project = 100
async function setup(tool: 'csv' | 'names' | undefined, change: object = {}, more: MockHandlers = {}) {
  // What was entered is kept for each project
  project++
  const csv = { ...csvPanel, ...change }
  const settings: Record<string, unknown> = {
    Param_Export_Delimiter: ',',
    Param_Import_Delimiter: ' ',
    Param_CSV_Append_Only: false,
  }
  const mock = mockBackend({
    'param/csv/panel': () => csv,
    'param/names/panel': () => ({ ...namesPanel, ...change }),
    'param/csv/import': () => done(),
    'param/csv/import-folder': () => done(),
    'param/csv/text': () => ({ text: 'ID,Name\n1,Wolf\n', kept: null, bytes: 15, rows: 1, notes: [] }),
    'param/csv/copy': () => done(),
    'param/csv/copy-kept': () => done(),
    'param/csv/save': () => done(),
    'param/csv/save-kept': () => done(),
    'param/csv/save-all': () => done(),
    'param/names/import': () => done(),
    'param/names/export': () => done(),
    'param/names/adjust': () => null,
    'param/names/replace': () => null,
    'param/names/from-alias': () => done(),
    'param/names/from-reference': () => done(),
    'platform/pick-folder': () => 'C:/csv',
    'platform/pick-file': () => 'C:/npc.csv',
    'platform/read-clipboard': () => 'ID,Name\n',
    'platform/write-clipboard': () => null,
    'settings/get': () => settings,
    'settings/set': ({ values }) => {
      Object.assign(settings, values)
      mock.emit({ kind: 'settings-changed', keys: Object.keys(values) })
      return null
    },
    ...more,
  })
  const page = tool ? await render(Panel, { tool, project }) : undefined
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  const button = (name: string) => page!.getByRole('button', { name, exact: true })
  const choose = async (label: string, option: string) => {
    await page!.getByRole('combobox', { name: new RegExp(`^${label}:`) }).click()
    await page!.getByRole('option', { name: option, exact: true }).click()
  }
  const changed = () => mock.emit({ kind: 'view-changed', project, editor: 'param', view: 0, change: 'Selection' })
  return { mock, page: page!, csv, settings, sent, button, choose, changed, project }
}

const input = 'PARAM_DataTransfer_Header_CSV_Input'

test('a typed CSV is imported by one click', async () => {
  const { page, button, sent } = await setup('csv')
  await button('PARAM_DataTransfer_Action_Import').click()
  await expect.element(page.getByText('PARAM_DataTransfer_No_Input')).toBeVisible()
  expect(sent('param/csv/import')).toEqual([])
  await page.getByRole('textbox', { name: input }).fill('ID,Name\n1,Wolf')
  await button('PARAM_DataTransfer_Action_Import').click()
  await expect.element(page.getByRole('status')).toHaveTextContent('done')
  expect(sent('param/csv/import')).toEqual([
    { param: 7, from: { kind: 'Text', text: 'ID,Name\n1,Wolf' }, into: { kind: 'All' } },
  ])
})

test('a single field has its own options', async () => {
  const { page, button, choose, sent, csv, changed } = await setup('csv')
  await expect.element(page.getByText('PARAM_DataTransfer_Checkbox_Append_Mode')).toBeVisible()
  await choose('PARAM_DataTransfer_Header_Import_Type', 'PARAM_ENUM_CsvImportType_Row_Name')
  await expect.element(page.getByText('PARAM_DataTransfer_Checkbox_Append_Mode')).not.toBeInTheDocument()
  await page.getByRole('checkbox', { name: 'PARAM_RowNames_Checkbox_Replace_Empty_Names_Only' }).click()
  await button('PARAM_DataTransfer_Action_File_Import').click()
  const options = { ignoreMissingRows: false, onlyVanillaNames: false, skipInvalidLines: false }
  await vi.waitFor(() =>
    expect(sent('param/csv/import')).toEqual([
      {
        param: 7,
        from: { kind: 'File', path: 'C:/npc.csv' },
        into: { kind: 'One', field: 'Name', onlyEmptyNames: true, ...options },
      },
    ]),
  )
  await choose('PARAM_DataTransfer_Header_Import_Type', 'PARAM_ENUM_CsvImportType_Specific_Field')
  await expect.element(button('PARAM_DataTransfer_Action_File_Import')).toHaveAttribute('aria-disabled', 'true')
  await choose('PARAM_DataTransfer_Header_Specific_Field', 'Health')
  await button('PARAM_DataTransfer_Action_File_Import').click()
  await vi.waitFor(() => expect(sent('param/csv/import')[1]).toMatchObject({ into: { kind: 'One', field: 'hp' } }))
  // Another param doesn't have the field
  Object.assign(csv, { param: 8, paramName: 'Bullet', fields: [{ path: 'speed', label: 'speed' }], docs: [8] })
  changed()
  await expect.element(button('PARAM_DataTransfer_Action_File_Import')).toHaveAttribute('aria-disabled', 'true')
})

test('a CSV that is too long for the page is imported without being shown', async () => {
  const text = 'x'.repeat(SHOWN_BYTES + 1)
  const { page, button, sent } = await setup('csv', {}, { 'platform/read-clipboard': () => text })
  await button('PARAM_MassEdit_Action_Paste_Clipboard').click()
  await expect.element(page.getByText('PARAM_DataTransfer_Input_Too_Long')).toBeVisible()
  await expect.element(page.getByRole('textbox', { name: input })).not.toBeInTheDocument()
  await button('PARAM_DataTransfer_Action_Import').click()
  await vi.waitFor(() => expect(sent('param/csv/import')).toHaveLength(1))
  expect((sent('param/csv/import')[0] as { from: { text: string } }).from.text === text).toBe(true)
  await button('PARAM_DataTransfer_Clear_Input').click()
  await expect.element(page.getByRole('textbox', { name: input })).toHaveValue('')
})

test('a folder is imported, and what was left out is shown', async () => {
  const report = done({
    notes: ['a note'],
    files: [
      { file: 'a.csv', kind: 'NoParam', message: 'no param for a.csv' },
      { file: 'b.csv', kind: 'Failed', message: 'line 3' },
    ],
  })
  const { page, button, choose, sent } = await setup(
    'csv',
    { param: null },
    { 'param/csv/import-folder': () => report },
  )
  await expect.element(button('PARAM_DataTransfer_Action_File_Import')).toHaveAttribute('aria-disabled', 'true')
  await choose('PARAM_DataTransfer_Header_Import_Mode', 'PARAM_ENUM_CsvExportType_All_Params')
  await button('PARAM_DataTransfer_Action_Import_From_Source').click()
  await expect.element(page.getByText('PARAM_DataTransfer_No_Folder')).toBeVisible()
  await button('PARAM_DataTransfer_Action_Set_Import_Directory').click()
  await expect
    .element(page.getByRole('textbox', { name: 'PARAM_DataTransfer_Header_Import_Directory' }))
    .toHaveValue('C:/csv')
  await button('PARAM_DataTransfer_Action_Import_From_Source').click()
  await expect.element(page.getByText('Left out: 2')).toBeVisible()
  await expect.element(page.getByText('a note')).toBeVisible()
  await expect.element(page.getByText('no param for a.csv')).toBeVisible()
  await expect.element(page.getByText('b.csv: line 3')).toBeVisible()
  expect(sent('param/csv/import-folder')).toEqual([{ folder: 'C:/csv', into: { kind: 'All' } }])
})

test('an export has the chosen fields and rows', async () => {
  const { page, button, choose, sent, csv, changed } = await setup('csv')
  await page.getByRole('tab', { name: 'PARAM_DataTransfer_Tab_Export' }).click()
  await button('PARAM_DataTransfer_Export_CSV_to_Window').click()
  await expect
    .element(page.getByRole('textbox', { name: 'PARAM_DataTransfer_Header_Export_Output' }))
    .toHaveValue('ID,Name\n1,Wolf\n')
  await expect.element(page.getByText('NpcParam: 1 rows, 1 KB')).toBeVisible()
  await button('PARAM_DataTransfer_Action_Copy_to_Clipboard').click()
  await vi.waitFor(() => expect(sent('platform/write-clipboard')).toEqual(['ID,Name\n1,Wolf\n']))

  await page.getByRole('checkbox', { name: 'Health' }).click()
  await choose('PARAM_DataTransfer_Header_Export_Type', 'PARAM_ENUM_CsvExportType_Selected_Rows')
  await button('PARAM_DataTransfer_Export_CSV_to_Window').click()
  await vi.waitFor(() => expect(sent('param/csv/text')).toHaveLength(2))
  expect(sent('param/csv/text')).toEqual([
    { source: { param: 7, rows: { kind: 'All' }, fields: { kind: 'All' } }, limit: SHOWN_BYTES },
    {
      source: {
        param: 7,
        rows: { kind: 'Selected', view: 0 },
        fields: { kind: 'Chosen', name: true, fields: ['mp'] },
      },
      limit: SHOWN_BYTES,
    },
  ])
  await button('PARAM_DataTransfer_FieldSelector_Clear_All').click()
  await expect.element(button('PARAM_DataTransfer_Export_CSV_to_Window')).toHaveAttribute('aria-disabled', 'true')

  // Another param has all of its fields again
  Object.assign(csv, { param: 8, paramName: 'Bullet', fields: [{ path: 'speed', label: 'speed' }], modified: 0 })
  changed()
  await expect.element(page.getByRole('checkbox', { name: 'speed' })).toBeChecked()
  await expect.element(button('PARAM_DataTransfer_Export_CSV_to_Window')).not.toHaveAttribute('aria-disabled', 'true')
  await choose('PARAM_DataTransfer_Header_Export_Type', 'PARAM_ENUM_CsvExportType_Modified_Rows')
  await expect.element(button('PARAM_DataTransfer_Export_CSV_to_Window')).toHaveAttribute('aria-disabled', 'true')
  await choose('PARAM_DataTransfer_Header_Export_Type', 'PARAM_ENUM_CsvExportType_All_Params')
  await expect.element(page.getByText('PARAM_DataTransfer_Export_Window_Section_Invalid')).toBeVisible()
})

test('an export that is too long is copied and saved as it was made', async () => {
  const { page, button, sent, csv, changed } = await setup(
    'csv',
    {},
    { 'param/csv/text': () => ({ text: null, kept: 9, bytes: 5 << 20, rows: 60000, notes: ['a note'] }) },
  )
  await page.getByRole('tab', { name: 'PARAM_DataTransfer_Tab_Export' }).click()
  await button('PARAM_DataTransfer_Export_CSV_to_Window').click()
  await expect.element(page.getByText('NpcParam: 60000 rows, 5.0 MB')).toBeVisible()
  await expect.element(page.getByText('PARAM_DataTransfer_Output_Too_Long')).toBeVisible()
  await expect.element(page.getByText('a note')).toBeVisible()
  // Whatever is shown and selected by now
  Object.assign(csv, { param: 8, paramName: 'Bullet', selected: 1 })
  changed()
  await button('PARAM_DataTransfer_Action_Copy_to_Clipboard').click()
  await vi.waitFor(() => expect(sent('param/csv/copy-kept')).toEqual([{ kept: 9 }]))
  await button('PARAM_DataTransfer_Action_Export_to_File').click()
  await vi.waitFor(() => expect(sent('param/csv/save-kept')).toEqual([{ kept: 9, folder: 'C:/csv' }]))
  await expect.element(page.getByText('NpcParam: 60000 rows, 5.0 MB')).toBeVisible()
  expect([...sent('platform/write-clipboard'), ...sent('param/csv/copy'), ...sent('param/csv/save')]).toEqual([])
})

test('an export to files', async () => {
  const { page, button, choose, sent, csv, changed } = await setup('csv')
  await page.getByRole('tab', { name: 'PARAM_DataTransfer_Tab_Export' }).click()
  await choose('PARAM_DataTransfer_Header_Export_Mode', 'PARAM_ENUM_CsvExportMode_File')
  await button('PARAM_DataTransfer_Action_Export_to_File').click()
  await expect.element(page.getByText('PARAM_DataTransfer_No_Folder')).toBeVisible()
  await page.getByRole('textbox', { name: 'PARAM_DataTransfer_Header_Export_Directory' }).fill('"D:/out"')
  await page.getByRole('textbox', { name: 'PARAM_DataTransfer_Header_Export_Filename' }).fill('npc')
  await button('PARAM_DataTransfer_Action_Export_to_File').click()
  await vi.waitFor(() => expect(sent('param/csv/save')).toMatchObject([{ folder: 'D:/out', file: 'npc' }]))
  const file = page.getByRole('textbox', { name: 'PARAM_DataTransfer_Header_Export_Filename' })
  // The name is for this param, or another one would take its place
  Object.assign(csv, { param: 8, paramName: 'Bullet' })
  changed()
  await expect.element(file).toHaveValue('')
  await button('PARAM_DataTransfer_Action_Export_to_File').click()
  await vi.waitFor(() =>
    expect(sent('param/csv/save')[1]).toMatchObject({ source: { param: 8 }, folder: 'D:/out', file: null }),
  )
  Object.assign(csv, { param: 7, paramName: 'NpcParam' })
  changed()
  await expect.element(file).toHaveValue('npc')
  await choose('PARAM_DataTransfer_Header_Export_Type', 'PARAM_ENUM_CsvExportType_Modified_Params')
  await expect.element(file).not.toBeInTheDocument()
  await button('PARAM_DataTransfer_Action_Export_to_File').click()
  await vi.waitFor(() => expect(sent('param/csv/save-all')).toEqual([{ folder: 'D:/out', modified: true }]))
})

test('the delimiter is one character', async () => {
  const { page, settings, sent } = await setup('csv')
  const field = page.getByRole('textbox', { name: 'PARAM_DataTransfer_Header_Delimiter' })
  await expect.element(field).toHaveValue(',')
  const type = async (text: string) => {
    await field.fill(text)
    await userEvent.keyboard('{Tab}')
  }
  await type('\\t')
  await vi.waitFor(() => expect(settings.Param_Export_Delimiter).toBe('\t'))
  await expect.element(field).toHaveValue('\\t')
  await type(';;')
  await vi.waitFor(() => expect(settings.Param_Export_Delimiter).toBe(';'))
  await expect.element(field).toHaveValue(';')
  await type('"')
  await expect.element(page.getByText('PARAM_DataTransfer_Invalid_Delimiter')).toBeVisible()
  await field.fill('|')
  await userEvent.keyboard('{Escape}')
  expect(settings.Param_Export_Delimiter).toBe(';')
  expect(sent('settings/set')).toHaveLength(2)
})

test('what was entered is there again after another tool', async () => {
  const { page, project, mock } = await setup('csv')
  await page.getByRole('textbox', { name: input }).fill('1,Wolf')
  await page.unmount()
  const again = await render(Panel, { tool: 'csv', project })
  await expect.element(again.getByRole('textbox', { name: input })).toHaveValue('1,Wolf')
  // Until the project is closed
  mock.emit({ kind: 'projects-changed', open: [], selected: null })
  expect(draftOf(project).csv.text).toBe('')
})

test('row names are imported and exported', async () => {
  const { page, button, choose, sent } = await setup('names')
  const one = 'PARAM_RowNames_Action_Import_Selected_Param'
  const all = 'PARAM_RowNames_Action_Import_All_Params'
  await page.getByRole('region', { name: 'PARAM_RowNames_Header_Standard' }).getByRole('button', { name: one }).click()
  await vi.waitFor(() => expect(sent('param/names/import')).toHaveLength(1))
  await choose('PARAM_RowNames_Header_Import_Language', 'Japanisch')
  await page.getByRole('region', { name: 'PARAM_RowNames_Header_Standard' }).getByRole('button', { name: all }).click()
  await vi.waitFor(() => expect(sent('param/names/import')).toHaveLength(2))
  await page.getByRole('region', { name: 'PARAM_RowNames_Header_JSON' }).getByRole('button', { name: all }).click()
  await vi.waitFor(() => expect(sent('param/names/import')).toHaveLength(3))
  await page.getByRole('region', { name: 'PARAM_RowNames_Header_CSV' }).getByRole('button', { name: one }).click()
  await vi.waitFor(() =>
    expect(sent('param/names/import')).toEqual([
      { param: 7, from: { kind: 'App', language: 'English' } },
      { param: null, from: { kind: 'App', language: 'Japanese' } },
      { param: null, from: { kind: 'Json', folder: 'C:/csv' } },
      { param: 7, from: { kind: 'Csv', file: 'C:/npc.csv' } },
    ]),
  )
  await page.getByRole('tab', { name: 'PARAM_RowNames_Export_Tab' }).click()
  await button('PARAM_RowNames_Action_Export_Selected_Param').last().click()
  await vi.waitFor(() => expect(sent('param/names/export')).toEqual([{ folder: 'C:/csv', format: 'Text', param: 7 }]))
})

test('nothing is imported when the user picks no file', async () => {
  const { page, sent } = await setup('names', {}, { 'platform/pick-folder': () => null })
  await page
    .getByRole('region', { name: 'PARAM_RowNames_Header_Legacy' })
    .getByRole('button', { name: 'PARAM_RowNames_Action_Import_All_Params' })
    .click()
  await vi.waitFor(() => expect(sent('platform/pick-folder')).toHaveLength(1))
  await new Promise((resolve) => setTimeout(resolve, 50))
  expect(sent('param/names/import')).toEqual([])
})

test('referenced rows and text can supply or receive names from the tool', async () => {
  const { page, button, choose, sent } = await setup('names')
  await page.getByRole('tab', { name: 'PARAM_RowNames_Tab_Edit' }).click()
  await page.getByRole('tab', { name: 'PARAM_RowNameManip_Inherit_Tab' }).click()
  const target = 'PARAM_RowNameManip_TargetField'
  await choose(target, 'Status effect')
  await button('PARAM_RowNameManip_Action_Inherit_Name_From_Ref').click()
  await button('PARAM_RowNameManip_Action_Proliferate_Name').click()
  await choose(target, 'Message')
  await page.getByRole('checkbox', { name: 'PARAM_RowNameManip_AppendName' }).click()
  await button('PARAM_RowNameManip_Action_Inherit_Name_From_FMG').click()
  await button('PARAM_RowWindow_Context_Action_Inherit_Name_From_Row_FMG').click()
  await vi.waitFor(() =>
    expect(sent('param/names/from-reference')).toEqual([
      { view: 0, rows: null, field: 'spEffect', from: 'Rows', append: ' ' },
      { view: 0, rows: null, field: 'spEffect', from: null, append: ' ' },
      { view: 0, rows: null, field: 'msgId', from: 'Texts', append: null },
      { view: 0, rows: null, field: '', from: 'RowTexts', append: null },
    ]),
  )
})

test('the names of the selected rows are edited', async () => {
  const { page, button, sent } = await setup('names')
  await page.getByRole('tab', { name: 'PARAM_RowNames_Tab_Edit' }).click()
  const prepend = button('PARAM_RowNameManip_Action_Prepend_Row_Name')
  await prepend.click()
  await expect.element(page.getByText('PARAM_RowNames_Enter_Text')).toBeVisible()
  await page.getByRole('textbox', { name: 'PARAM_RowNameManip_Text_to_Add' }).fill('Old ')
  await prepend.click()
  await expect.element(page.getByText('PARAM_RowNames_Unchanged')).toBeVisible()
  await page.getByRole('textbox', { name: 'PARAM_RowNameManip_Insert_Index' }).fill('-1')
  const insert = button('PARAM_RowNameManip_Action_Insert_Row_Name')
  await insert.click()
  await expect.element(page.getByText('PARAM_RowNames_Invalid_Index')).toBeVisible()
  await page.getByRole('textbox', { name: 'PARAM_RowNameManip_Insert_Index' }).fill('2')
  await insert.click()
  await vi.waitFor(() =>
    expect(sent('param/names/adjust')).toEqual([
      { view: 0, rows: null, adjust: { kind: 'Prepend', text: 'Old ' } },
      { view: 0, rows: null, adjust: { kind: 'Insert', text: 'Old ', at: 2 } },
    ]),
  )

  await page.getByRole('tab', { name: 'PARAM_RowNameManip_Inherit_Tab' }).click()
  await button('PARAM_RowNameManip_Action_Inherit_Name_From_Alias').click()
  await vi.waitFor(() =>
    expect(sent('param/names/from-alias')).toEqual([
      { view: 0, rows: null, field: 'sfxId', append: true, prefix: ' ' },
    ]),
  )

  await page.getByRole('tab', { name: 'PARAM_RowNameManip_Replace_Tab' }).click()
  const target = 'PARAM_RowNameManip_Target_Strings_Header'
  await page.getByRole('textbox', { name: `${target} 1` }).fill('a')
  await button('PARAM_RowNameManip_Target_String_Add_TT').click()
  await page.getByRole('textbox', { name: `${target} 2` }).fill('b')
  await page.getByRole('textbox', { name: 'PARAM_RowNameManip_Replacement_String_Header' }).fill('c')
  await button('PARAM_RowNameManip_Action_Replace').click()
  await vi.waitFor(() =>
    expect(sent('param/names/replace')).toEqual([{ view: 0, rows: null, texts: ['a', 'b'], by: 'c' }]),
  )
})

test('generated names are shown before they are given', async () => {
  let preview: GeneratedNames | null = null
  const lists = fakeLists({
    'param/names/generated': [
      { id: 1, cells: ['NpcParam', '20100000', 'Blaidd', 'Param Rule', 'By its ID', ''] },
      { id: 2, cells: ['Bullet', '8000', 'Arrow', 'Referenced By', 'By a weapon', 'Old'] },
    ],
  })
  const { page, button, sent, mock, project } = await setup(
    'names',
    {},
    {
      ...lists.handlers,
      'param/names/generated': () => preview,
      'param/names/generate': ({ apply }) => {
        const found = { names: 2, params: 2 }
        if (!apply) preview = found
        return found
      },
      'param/names/apply-generated': () => {
        const given = preview!
        preview = null
        return given
      },
      'param/names/clear-generated': () => {
        preview = null
        return null
      },
      'param/names/reread-animations': () => null,
      'project/navigate': () => null,
    },
  )
  await page.getByRole('tab', { name: 'PARAM_RowNames_Tab_Generate' }).click()
  const checkbox = (name: string) => page.getByRole('checkbox', { name })
  await expect.element(checkbox('PARAM_RowNameGen_Source_Animations')).toBeChecked()
  await checkbox('PARAM_RowNameGen_Source_Animations').click()
  await checkbox('PARAM_RowNameGen_Option_Source_Label').click()
  await expect.element(button('PARAM_RowNameGen_Action_Apply')).not.toBeInTheDocument()
  await button('PARAM_RowNameGen_Action_Selected_Rows').click()
  const summary = page.getByRole('status').filter({ hasText: '2 names in 2 params' })
  await expect.element(summary).toBeVisible()
  expect(sent('param/names/generate')).toEqual([
    {
      view: 0,
      scope: 'SelectedRows',
      options: expect.objectContaining({ animations: false, sourceLabel: true, paramRules: true, itemLotMap: false }),
      apply: false,
    },
  ])

  // A name leads to its row
  await page.getByRole('button', { name: /Bullet\s+8000\s+Arrow/ }).click()
  await vi.waitFor(() => expect(sent('project/navigate')).toEqual(['param/select/-1/Bullet/8000']))

  await button('PARAM_RowNameGen_Action_Apply').click()
  await expect.element(summary).not.toBeInTheDocument()
  expect(sent('param/names/apply-generated')).toHaveLength(1)

  await button('PARAM_RowNameGen_Action_All_Params').click()
  await button('PARAM_RowNameGen_Action_Clear').click()
  await expect.element(summary).not.toBeInTheDocument()
  expect(sent('param/names/clear-generated')).toHaveLength(1)

  // The params that it was for are gone after they were loaded again
  await button('PARAM_RowNameGen_Action_Selected_Param').click()
  await expect.element(summary).toBeVisible()
  preview = null
  mock.emit({ kind: 'doc-changed', project, cause: { kind: 'Replace' }, version: 9, docs: [7], ids: 'All' })
  await expect.element(summary).not.toBeInTheDocument()
  // The menus use the same options
  expect(draftOf(project).names.generated.animations).toBe(false)
})

test('nothing can be edited without a selection', async () => {
  const { page, button } = await setup('names', { selected: 0 })
  await page.getByRole('tab', { name: 'PARAM_RowNames_Tab_Edit' }).click()
  await expect.element(button('PARAM_RowNameManip_Action_Clear_Row_Name')).toHaveAttribute('aria-disabled', 'true')
})

const isOpen = () => document.querySelector('dialog') !== null

test('the dialog for names is for the rows it was opened for', async () => {
  const { mock, project, sent } = await setup(undefined)
  const onclose = vi.fn()
  const page = await render(NamesDialog, { api: projectApi(project), view: 0, rows: [11, 12], edit: 'Append', onclose })
  await page.getByRole('textbox', { name: 'PARAM_RowNameManip_Text_to_Add' }).fill('!')
  const apply = page.getByRole('button', { name: 'PARAM_RowNameManip_Action_Postpend_Row_Name' })
  await apply.click()
  // Nothing changed, so it stays and says so
  await expect.element(page.getByText('PARAM_RowNames_Unchanged')).toBeVisible()
  mock.use({ 'param/names/adjust': () => ({ docs: [7], version: 2, changed: 'All', revealed: null }) as never })
  await apply.click()
  await vi.waitFor(() => expect(onclose).toHaveBeenCalledOnce())
  expect(isOpen()).toBe(false)
  const args = { view: 0, rows: [11, 12], adjust: { kind: 'Append', text: '!' } }
  expect(sent('param/names/adjust')).toEqual([args, args])
})

test('a reference dialog keeps its opening selection and offers matching fields', async () => {
  const { project, sent } = await setup(undefined)
  const props = { api: projectApi(project), view: 0, rows: [11, 12], edit: 'Give' as const, onclose: vi.fn() }
  await render(NamesDialog, props)
  await expect.element(page.getByRole('combobox', { name: /: Status effect$/ })).toBeVisible()
  expect(sent('param/names/panel')).toContainEqual({ view: 0, rows: [11, 12] })
  await page.getByRole('button', { name: 'PARAM_RowNameManip_Action_Proliferate_Name' }).click()
  await vi.waitFor(() => expect(props.onclose).toHaveBeenCalledOnce())
  expect(sent('param/names/from-reference')).toEqual([
    { view: 0, rows: [11, 12], field: 'spEffect', from: null, append: ' ' },
  ])
})

test('what an alias edit left out is said once its dialog is closed', async () => {
  const report = done({ notes: ['1 without an alias'] })
  const { project, sent } = await setup(undefined, {}, { 'param/names/from-alias': () => report })
  const props = { api: projectApi(project), view: 0, rows: [11, 12], edit: 'Alias' as const, onclose: vi.fn() }
  await render(NamesDialog, props)
  await expect.element(page.getByRole('combobox', { name: /: Particle$/ })).toBeVisible()
  await page.getByRole('button', { name: 'PARAM_RowNameManip_Action_Inherit_Name_From_Alias' }).click()
  await expect.element(page.getByText('1 without an alias')).toBeVisible()
  expect(sent('param/names/from-alias')).toEqual([
    { view: 0, rows: [11, 12], field: 'sfxId', append: true, prefix: ' ' },
  ])
  await userEvent.keyboard('{Escape}')
  await vi.waitFor(() => expect(isOpen()).toBe(false))
})

test('the export dialog follows the delimiter', async () => {
  const { mock, project, sent } = await setup(undefined)
  const source = { param: 7, rows: { kind: 'All' as const }, fields: { kind: 'One' as const, field: 'Name' } }
  const onclose = vi.fn()
  const page = await render(ExportDialog, {
    api: projectApi(project),
    source,
    name: 'NpcParam',
    field: 'Name',
    onclose,
  })
  const output = page.getByRole('textbox', { name: 'PARAM_DataTransfer_Header_Export_Output' })
  await expect.element(output).toHaveValue('ID,Name\n1,Wolf\n')
  mock.use({ 'param/csv/text': () => ({ text: 'ID;Name\n1;Wolf\n', kept: null, bytes: 15, rows: 1, notes: [] }) })
  await page.getByRole('textbox', { name: 'PARAM_DataTransfer_Header_Delimiter' }).fill(';')
  await userEvent.keyboard('{Enter}')
  await expect.element(output).toHaveValue('ID;Name\n1;Wolf\n')
  expect(sent('param/csv/text')).toHaveLength(2)
  await page.getByRole('button', { name: 'KIT_Close' }).last().click()
  await vi.waitFor(() => expect(onclose).toHaveBeenCalledOnce())
})

test('the import dialog stays open and says what went wrong', async () => {
  const { mock, project, sent } = await setup(
    undefined,
    {},
    {
      'param/csv/import': () => {
        throw new ApiError({ code: 'Invalid', message: 'line 2 is wrong', details: null })
      },
    },
  )
  const onclose = vi.fn()
  const page = await render(ImportDialog, {
    api: projectApi(project),
    param: 7,
    name: 'NpcParam',
    field: 'Name',
    onclose,
  })
  await page.getByRole('textbox', { name: input }).fill('1,Wolf')
  const apply = page.getByRole('button', { name: 'PARAM_MassEdit_Action_Import_CSV' })
  await apply.click()
  await expect.element(page.getByText('line 2 is wrong')).toBeVisible()
  mock.use({ 'param/csv/import': () => done({ message: '1 cell' }) })
  await apply.click()
  await expect.element(page.getByText('1 cell')).toBeVisible()
  expect(isOpen()).toBe(true)
  expect(sent('param/csv/import')[1]).toMatchObject({ param: 7, into: { kind: 'One', field: 'Name' } })
  // The page has the same text
  expect(draftOf(project).csv.text).toBe('1,Wolf')
  await userEvent.keyboard('{Escape}')
  await vi.waitFor(() => expect(onclose).toHaveBeenCalledOnce())
})

test('the last start of a job counts', async () => {
  const answers: ((report: TransferReport) => void)[] = []
  await setup(undefined, {}, { 'param/csv/copy': () => new Promise((resolve) => answers.push(resolve)) })
  const job = new Job<TransferReport>()
  const start = () =>
    job.run((options) =>
      projectApi(project).startTask(
        'param/csv/copy',
        { param: 7, rows: { kind: 'All' }, fields: { kind: 'All' } },
        options,
      ),
    )
  const first = start()
  await vi.waitFor(() => expect(answers).toHaveLength(1))
  const second = start()
  await vi.waitFor(() => expect(answers).toHaveLength(2))
  expect(await first).toBeUndefined()
  expect(job.running).toBe(true)
  answers[1]!(done({ message: 'second' }))
  expect((await second)?.message).toBe('second')
  expect(job.running).toBe(false)
  expect(job.error).toBeUndefined()
})

test('a shortcut and a link open a window', async () => {
  const { project, sent } = await setup(undefined)
  const context = { api: projectApi(project), editor: 'param', view: 3, history: { editor: 'param', view: 0 } }
  await import('./panels')
  const shortcut = [...shortcuts.values()].find(({ id }) => id === 'ParamEditor_Export_CSV_Names')
  shortcut?.run(context)
  await vi.waitFor(() =>
    expect(sent('param/csv/text')).toMatchObject([
      { source: { param: 7, rows: { kind: 'Selected', view: 3 }, fields: { kind: 'One', field: 'Name' } } },
    ]),
  )
  await expect.element(page.getByRole('dialog')).toBeVisible()
  await userEvent.keyboard('{Escape}')
  await vi.waitFor(() => expect(isOpen()).toBe(false))

  const act = { show: vi.fn(), import: vi.fn() }
  followLink('param/menu/massEditSingleCSVExport/hp/ModifiedRows', act)
  followLink('param/menu/massEditCSVExport/AllRows', act)
  followLink('param/menu/massEditSingleCSVImport/Name', act)
  followLink('param/menu/ctrlVPopup', act)
  // C# itself gives the number for the selected rows
  followLink('param/menu/massEditSingleCSVExport/Name/2', act)
  followLink('param/menu/massEditCSVExport/1', act)
  // C# opens nothing for these
  followLink('param/menu/massEditCSVExport/3', act)
  followLink('param/menu/massEditCSVExport', act)
  followLink('param/menu/massEditSingleCSVExport/Name', act)
  expect(act.show.mock.calls).toEqual([['Modified', 'hp'], ['All'], ['Selected', 'Name'], ['Modified']])
  expect(act.import.mock.calls).toEqual([['Name']])
})

const labels = (items: MenuItem[]) =>
  items.map((item) => (typeof item === 'object' && 'label' in item ? item.label : ''))
const find = (items: MenuItem[], ...path: string[]) => {
  let found: Extract<MenuItem, { label: string }> | undefined
  for (const label of path) {
    found = (found ? (found.items ?? []) : items).find(
      (item): item is Extract<MenuItem, { label: string }> =>
        typeof item === 'object' && 'label' in item && item.label === label,
    )
    if (!found) throw new Error(`no ${label}`)
  }
  return found!
}

test('the Tools menu', () => {
  const settings = {
    Param_Export_Delimiter: '|',
    Param_CSV_Append_Only: true,
    Param_CSV_Replace_Row: false,
    Param_CSV_Ignore_Existing_Rows: false,
    Param_RowNameImport_ReplaceEmptyNamesOnly: true,
  }
  const act = Object.fromEntries(
    ['show', 'save', 'saveAll', 'import', 'importFile', 'set', 'importNames', 'exportNames', 'generateNames'].map(
      (name) => [name, vi.fn()],
    ),
  ) as unknown as TransferActions
  const menu = (live: Partial<Live>) => toolsMenu({ csv: csvPanel, names: namesPanel, settings, ...live }, act)
  const [csv, names] = ['PARAM_Tools_Header_Data_Transfer', 'PARAM_Tools_Header_Row_Names']
  const items = menu({})
  const exported = [csv, 'PARAM_DataTransfer_Header_Export_CSV']
  const rows = 'PARAM_DataTransfer_Export_Header_Selected_Rows'
  const field = [rows, 'PARAM_DataTransfer_Header_Export_to_File', 'PARAM_DataTransfer_Header_Export_Specific_Field']
  find(items, ...exported, ...field, 'Health').onselect?.()
  expect(act.save).toHaveBeenCalledWith('Selected', 'hp')
  find(
    items,
    names,
    'PARAM_RowNames_Menu_Header_Import',
    'Japanisch Names',
    'PARAM_RowNames_Language_All_Params',
  ).onselect?.()
  expect(act.importNames).toHaveBeenCalledWith({ kind: 'App', language: 'Japanese' }, true)

  find(items, names, 'PARAM_RowNameGen_Menu_Header', 'PARAM_RowNameGen_Action_All_Params').onselect?.()
  expect(act.generateNames).toHaveBeenCalledWith('AllParams')

  const delimiter = find(items, csv, 'PARAM_DataTransfer_Header_CSV_Settings', 'PARAM_DataTransfer_Header_Delimiter')
  // One that isn't among the usual ones is there too
  expect(labels(delimiter.items!)).toHaveLength(4)
  expect(delimiter.items!.map((item) => typeof item === 'object' && 'checked' in item && item.checked)).toEqual([
    false,
    false,
    false,
    true,
  ])

  const none = menu({ csv: { ...csvPanel, param: null, rows: 0, modified: 0, selected: 0, fields: [] } })
  expect(find(none, ...exported, rows).disabled).toBeTruthy()
  expect(find(none, csv, 'PARAM_DataTransfer_Header_Import_CSV').disabled).toBeTruthy()
  // Every param can be exported while none is shown
  expect(find(none, ...exported, 'PARAM_DataTransfer_Export_Header_All_Params').disabled).toBe(false)
  expect(toolsMenu(undefined, act)).toHaveLength(2)

  const inherit = (names: NamesPanel) =>
    find(
      [
        nameItems(
          names,
          () => {},
          () => {},
          () => {},
        ),
      ],
      'PARAM_RowWindow_Context_Name_Manipulation_Header',
      'PARAM_RowNameManip_Inherit_Tab',
      'PARAM_RowWindow_Context_Action_Inherit_Name_From_Alias',
    ).disabled
  expect(inherit(namesPanel)).toBe(false)
  expect(inherit({ ...namesPanel, aliasFields: [] })).toBe('PARAM_RowNames_No_Alias_Fields')
})
