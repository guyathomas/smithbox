import { expect, test, vi } from 'vitest'
import { userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import type { EmevdCatalog, EmevdInstruction } from '../../../bindings/ed-emevd/emevd_core'
import type {
  EmevdMassEdit,
  EmevdMassEditState,
  EmevdSearchState,
  EmevdTemplateField,
  EmevdTemplateInfo,
  FilledEmevdTemplate,
  FillEmevdTemplate,
} from '../../../bindings/ed-emevd/tools'
import type { EmevdScriptView, EmevdViewPanel } from '../../../bindings/ed-emevd/ui'
import Tool from './Tool.test.svelte'

setTexts({
  EMEVD_Scan_Results_Done: '{0} found for {1}',
  EMEVD_SearchTool_Value_Invalid: '{0} is no number',
  EMEVD_CalledByTool_Subject: 'calls to {0}',
  EMEVD_CalledByTool_Scope_File: '{0} in {1}',
  EMEVD_CalledByTool_Scope_All: '{0} of {1}, by all',
  EMEVD_MassEditTool_Apply: 'Apply {0}',
  EMEVD_MassEditTool_Changes_Done: '{0} in {1} ({2})',
  EMEVD_ProblemsTool_Count: '{0} in {1}: {2}',
  EMEVD_Problem_GotoNoLabel: 'No label',
  EMEVD_TemplatesTool_Fill_Preview: 'Inserts {0} ({1})',
  EMEVD_TemplatesTool_Fill_Values: '{0}: {1}',
  EMEVD_TemplatesTool_Fill_Skipped: '{0} not in {1}',
  EMEVD_TemplatesTool_Per_Copy: 'An event for each of {0}',
  EMEVD_TemplatesTool_Per_Copy_Ids: '{0} to {1}',
  EMEVD_TemplatesTool_Save_Exists: '{0} is there',
  EMEVD_TemplatesTool_Save_Selection: 'Save {0}',
  EMEVD_Script_Hat_Title: 'When event {0} starts',
})

const none = { text: '', exact: false }
const panel: EmevdViewPanel = {
  version: 1,
  file: { file: 3, name: 'm10', read: true, problem: null },
  event: 10,
  lines: [],
  active: null,
  fileSearch: none,
  eventSearch: none,
  scriptSearch: none,
  canGoBack: false,
  copied: 0,
}
const script: EmevdScriptView = {
  event: 10,
  id: 5000,
  name: 'Door',
  rest: 'Restart',
  comment: null,
  slots: [],
  lines: [],
  rows: [],
  brackets: [],
  laneCount: 0,
  undecodedLines: 0,
  badParams: 0,
  brokenJumps: 0,
  matches: null,
} as unknown as EmevdScriptView

const instruction = (id: number, name: string): EmevdInstruction => ({
  id,
  key: `2003[0${id}]`,
  name,
  args: [],
  repeats: false,
  uses: 1,
  confidence: 'Certain',
  warnings: null,
  wraps: null,
})
const catalog: EmevdCatalog = {
  game: 'DS3',
  classes: [
    { bank: 2003, name: 'Event', instructions: [instruction(1, 'Set Flag'), instruction(2, 'Play Sound')] },
    { bank: 1000, name: 'System', instructions: [{ ...instruction(4, 'End'), key: '1000[04]' }] },
  ],
  enums: [],
}

/** Each test has a project of its own, as what is written in the forms stays. */
let project = 200
async function setup(
  which: 'search' | 'callers' | 'massEdit' | 'problems' | 'palette' | 'templates',
  more: MockHandlers = {},
) {
  project++
  const lists = fakeLists({
    'emevd/search': [{ id: 51, cells: ['m10: event 5, line 1', 'Set Flag: Flag'] }],
    'emevd/callers': [{ id: 52, cells: ['m10: event 0, line 2', 'Initialize Event'] }],
    'emevd/mass-edit': [
      { id: 0, cells: ['m10: event 5, line 1', 'Set Flag: Flag', '71', '1071', '1'] },
      { id: 1, cells: ['m10: event 5, line 2', 'Wait: Area', '10', "1010 (doesn't fit u8)", 'x'] },
    ],
    'emevd/problems': [{ id: 0, cells: ['Event 5, line 8', 'EMEVD_Problem_GotoNoLabel', 'label 5', ''] }],
  })
  const mock = mockBackend({
    ...lists.handlers,
    'emevd/view': () => panel,
    'emevd/view/script': () => script,
    'emevd/selection/can-wrap': () => false,
    'emevd/catalog': () => catalog,
    'emevd/search/asked': () => null,
    'emevd/search/state': () => null,
    'emevd/mass-edit/state': () => null,
    'settings/get': () => ({ EmevdEditor_Structured_View: true }),
    'settings/set': () => null,
    ...more,
  })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  return {
    sent,
    page: await render(Tool, { which, project, script: 'emevd/search/asked' in more || which === 'palette' }),
  }
}

test('searching for a value', async () => {
  const state: EmevdSearchState = { run: 5, subject: 'value 71', found: 1 }
  let last: EmevdSearchState | null = null
  const { page, sent } = await setup('search', {
    'emevd/search/state': () => last,
    'emevd/search/run': () => (last = state),
    'emevd/search/clear': () => (last = null),
  })
  const value = page.getByRole('textbox', { name: 'EMEVD_SearchTool_Value_Header' })
  const search = page.getByRole('button', { name: 'EMEVD_SearchTool_Search' })
  await search.click()
  await value.fill('7x')
  await search.click()
  await expect.element(page.getByText('7x is no number')).toBeVisible()
  expect(sent('emevd/search/run')).toEqual([])
  await value.fill('0x47')
  await userEvent.keyboard('{Enter}')
  const query = { value: 71, instruction: '', matchFloats: false, scope: 'File' }
  await vi.waitFor(() => expect(sent('emevd/search/run')).toEqual([{ view: 0, query }]))
  await expect.element(page.getByText('1 found for value 71')).toBeVisible()
  await page.getByRole('option').click()
  await vi.waitFor(() => expect(sent('list/select')).toHaveLength(1))
  await page.getByRole('button', { name: 'EMEVD_SearchTool_Clear' }).click()
  await expect.element(page.getByRole('option')).not.toBeInTheDocument()
  await expect.element(value).toHaveValue('')
})

test('a search needs something to look in', async () => {
  const { page } = await setup('search', { 'emevd/view': () => ({ ...panel, file: null, event: null }) })
  const search = page.getByRole('button', { name: 'EMEVD_SearchTool_Search' })
  await expect.element(search).toBeDisabled()
  await page.getByRole('combobox').click()
  await userEvent.keyboard('{End}{Enter}')
  await expect.element(search).toBeEnabled()
})

test('a link searches all files', async () => {
  let asked: string | null = '71'
  const { page, sent } = await setup('search', {
    'emevd/search/asked': () => asked,
    'emevd/search/take': () => {
      const value = asked
      asked = null
      return value
    },
    'emevd/search/run': () => null,
  })
  const query = { value: 71, instruction: '', matchFloats: false, scope: 'AllFiles' }
  await vi.waitFor(() => expect(sent('emevd/search/run')).toEqual([{ view: 0, query }]))
  await expect.element(page.getByRole('textbox', { name: 'EMEVD_SearchTool_Value_Header' })).toHaveValue('71')
})

test('who starts an event', async () => {
  const own = { version: 1, event: '5000 Door', id: 5000, file: 'm10', shared: false, run: null, found: 1 }
  const first = await setup('callers', { 'emevd/callers': () => own })
  await expect.element(first.page.getByText('5000 Door in m10')).toBeVisible()
  await expect.element(first.page.getByText('1 found for calls to 5000')).toBeVisible()
  await expect.element(first.page.getByRole('option')).toHaveTextContent('m10: event 0, line 2 Initialize Event')
  await first.page.unmount()

  let found: number | null = null
  const { page, sent } = await setup('callers', {
    'emevd/callers': () => ({ ...own, shared: true, run: found && 8, found }),
    'emevd/callers/find': () => (found = 1),
  })
  await expect.element(page.getByText('5000 Door of m10, by all')).toBeVisible()
  await page.getByRole('button', { name: 'EMEVD_CalledByTool_Find' }).click()
  await expect.element(page.getByText('1 found for calls to 5000')).toBeVisible()
  expect(sent('emevd/callers/find')).toEqual([{ view: 0 }])
})

test('many values are changed after a look at the list', async () => {
  const edit: EmevdMassEdit = {
    from: 10,
    to: 71,
    role: 'Param',
    param: 'SpEffectParam',
    instruction: '',
    callTargets: false,
    add: true,
    number: -5,
    scope: 'File',
  }
  const state: EmevdMassEditState = {
    run: 4,
    edit,
    subject: '10-71 plus -5',
    found: 2,
    files: 1,
    misfits: 1,
    included: 1,
  }
  let last: EmevdMassEditState | null = null
  const { page, sent } = await setup('massEdit', {
    'emevd/mass-edit/state': () => last,
    'emevd/mass-edit/preview': () => (last = state),
    'emevd/mass-edit/include': () => state,
    'emevd/mass-edit/apply': () => {
      last = null
      return { changed: 1, files: 1, stale: 0 }
    },
  })
  await expect.element(page.getByText('EMEVD_MassEditTool_Need_From')).toBeVisible()
  await page.getByRole('textbox', { name: 'EMEVD_MassEditTool_From_Hint' }).fill('100')
  await page.getByRole('textbox', { name: 'EMEVD_MassEditTool_To_Hint' }).fill('71')
  await userEvent.keyboard('{Tab}')
  await expect.element(page.getByText('EMEVD_MassEditTool_Bad_Range')).toBeVisible()
  await page.getByRole('textbox', { name: 'EMEVD_MassEditTool_From_Hint' }).fill('10')
  await userEvent.keyboard('{Tab}')
  await expect.element(page.getByText('EMEVD_MassEditTool_Need_Operand')).toBeVisible()

  await page.getByRole('combobox', { name: /Only_Header/ }).click()
  await page.getByRole('option', { name: 'EMEVD_MassEditTool_Role_Param' }).click()
  await page.getByRole('textbox', { name: 'EMEVD_MassEditTool_Param_Hint' }).fill('SpEffectParam')
  await page.getByRole('combobox', { name: /Change_Header/ }).click()
  await page.getByRole('option', { name: 'EMEVD_MassEditTool_Op_Add' }).click()
  const number = page.getByRole('textbox', { name: 'EMEVD_MassEditTool_Add_Hint' })
  await number.fill('-5')
  await userEvent.keyboard('{Enter}')
  await vi.waitFor(() => expect(sent('emevd/mass-edit/preview')).toEqual([{ view: 0, edit }]))
  await expect.element(page.getByText('2 in 1 (10-71 plus -5)')).toBeVisible()

  const boxes = page.getByRole('option').getByRole('checkbox')
  await expect.element(boxes.nth(0)).toBeChecked()
  await expect.element(boxes.nth(1)).toBeDisabled()
  await boxes.nth(0).click()
  const include = { view: 0, run: 4, changes: [0], included: false }
  await vi.waitFor(() => expect(sent('emevd/mass-edit/include')).toEqual([include]))

  // The list is of what was written before
  const apply = page.getByRole('button', { name: 'Apply 1' })
  await number.fill('6')
  await userEvent.keyboard('{Tab}')
  await expect.element(apply).toBeDisabled()
  await number.fill('-5')
  await userEvent.keyboard('{Tab}')
  await apply.click()
  await vi.waitFor(() => expect(sent('emevd/mass-edit/apply')).toEqual([{ view: 0, run: 4 }]))
  await expect.element(page.getByRole('button', { name: 'Apply 0' })).toBeDisabled()
})

test('the problems of the file', async () => {
  const { page, sent } = await setup('problems', {
    'emevd/problems': () => ({ version: 1, file: 'm10', count: 2, kinds: [['GotoNoLabel', 2]] }),
  })
  await expect.element(page.getByText('2 in m10: No label 2')).toBeVisible()
  await expect.element(page.getByRole('option')).toHaveTextContent('Event 5, line 8 No label label 5')
  await page.getByRole('textbox').fill('label')
  const args = { view: 0, filter: 'label', exact: false }
  await vi.waitFor(() => expect(sent('list/refresh').at(-1)).toMatchObject({ args }))
  await page.unmount()
  const other = await setup('problems', { 'emevd/problems': () => null })
  await expect.element(other.page.getByText('EMEVD_ProblemsTool_No_File')).toBeVisible()
})

test('instructions of the palette are put into the event', async () => {
  const { page, sent } = await setup('palette', {
    'emevd/selection/insert': () => null,
    'emevd/lines/insert': () => null,
  })
  await page.getByText('System').click()
  await page.getByRole('button', { name: 'End 1000[04]' }).dblClick()
  await vi.waitFor(() => expect(sent('emevd/selection/insert')).toEqual([{ view: 0, bank: 1000, id: 4 }]))
  await page.getByRole('textbox', { name: 'EMEVD_PaletteTool_Instructions_Header' }).fill('flag')
  await expect.element(page.getByText('System')).not.toBeInTheDocument()

  const flag = page.getByRole('button', { name: 'Set Flag 2003[01]' })
  await userEvent.dragAndDrop(flag, page.getByText(/When event 5000 starts/))
  const lines = { Instruction: { bank: 2003, id: 1 } }
  await vi.waitFor(() => expect(sent('emevd/lines/insert')).toEqual([{ view: 0, event: 10, place: 'Top', lines }]))
})

const field: EmevdTemplateField = {
  name: 'Target Entity ID',
  role: 'Entity',
  roleType: null,
  fill: { mode: 'Value', value: '1000', from: '1000', to: '1000', step: '1', list: '1000' },
  uses: 2,
  lines: [0, 3],
}
const door: EmevdTemplateInfo = {
  id: 7,
  name: 'Open Door',
  category: 'Object',
  description: 'A door that opens',
  own: false,
  source: 'm10 5000',
  link: 'emevd/select/m10/5000',
  lines: 4,
  params: 1,
  fields: [field],
}
const mine: EmevdTemplateInfo = { ...door, id: 8, name: 'My Boss', own: true, link: null, description: '', fields: [] }

/** One copy for a value, three for anything else, and none for a text that isn't a number. */
function fill({ fills, only }: FillEmevdTemplate): FilledEmevdTemplate {
  const made = { version: 1, problem: null, copies: 1, lines: 4, skipped: 0, values: [], hazards: [], filter: null }
  const [first] = fills
  if (!first || first.mode === 'Value') return first?.value === 'x' ? { ...made, problem: 'x is no number' } : made
  return {
    ...made,
    ...{ copies: 3, lines: 12, skipped: only ? 2 : 0, hazards: ['Labels', 'Waits'] },
    values: [{ name: 'Target Entity ID', text: '1000, 1001, 1002' }],
    filter: { field: 'Target Entity ID', map: 'm10', kinds: ['Part: Enemy'] },
  }
}

async function templates(more: MockHandlers = {}) {
  let all = [mine, door]
  const { page, sent } = await setup('templates', {
    'emevd/templates/load': () => null,
    'emevd/templates': () => ({ templates: all }),
    'emevd/templates/filled': (args) => fill(args as FillEmevdTemplate),
    'emevd/templates/last-id': () => ({ id: 5003 }),
    'emevd/templates/insert-lines': () => null,
    'emevd/templates/insert-events': () => null,
    'emevd/templates/check-name': (name) => (!name ? 'Empty' : name === 'My Boss' ? 'Taken' : 'Free'),
    'emevd/templates/save': () => ((all = [...all, { ...mine, id: 9, name: 'New' }]), 9),
    'emevd/templates/archive': () => ((all = [door]), null),
    'emevd/event/suggest-id': () => ({ id: 5001 }),
    'emevd/event/check-id': (args) => ((args as { id: number }).id === 5000 ? 'Taken by another' : null),
    ...more,
  })
  const button = (name: string | RegExp) => page.getByRole('button', { name })
  return { page, sent, button }
}

test('a template is filled in and inserted', async () => {
  const { page, sent, button } = await templates()
  await page.getByText('Object (1)').click()
  await button('Open Door').click()
  await expect.element(page.getByText('A door that opens')).toBeVisible()
  const value = page.getByRole('textbox', { name: 'EMEVD_TemplatesTool_Fill_Mode_Value' })
  await expect.element(value).toHaveValue('1000')
  await value.fill('x')
  await expect.element(page.getByText('x is no number')).toBeVisible()
  await expect.element(button('EMEVD_TemplatesTool_Insert_Lines')).toBeDisabled()
  await value.fill('1005')
  await button('EMEVD_TemplatesTool_Insert_Lines').click()
  const args = { view: 0, template: 7, fills: [{ ...field.fill, value: '1005' }], only: 'All' }
  await vi.waitFor(() => expect(sent('emevd/templates/insert-lines')).toEqual([args]))
  await button('EMEVD_TemplatesTool_Defaults').click()
  await expect.element(value).toHaveValue('1000')
})

test('a range makes an event for each copy', async () => {
  const { page, sent, button } = await templates()
  await page.getByText('Object (1)').click()
  await button('Open Door').click()
  await page.getByRole('combobox', { name: /Target Entity ID/ }).click()
  await page.getByRole('option', { name: 'EMEVD_TemplatesTool_Fill_Mode_Range' }).click()
  await page.getByRole('textbox', { name: 'EMEVD_TemplatesTool_Fill_To' }).fill('1004')
  await expect.element(page.getByText('Inserts 3 (12)')).toBeVisible()
  await expect.element(page.getByText('Target Entity ID: 1000, 1001, 1002')).toBeVisible()
  await expect.element(page.getByText('2 not in m10')).toBeVisible()
  // Only the enemies, and then any value
  await page.getByRole('combobox', { name: /Only_Entities/ }).click()
  await page.getByRole('option', { name: 'Part: Enemy' }).click()
  await vi.waitFor(() => expect(sent('emevd/templates/filled').at(-1)).toMatchObject({ only: { Kind: 'Part: Enemy' } }))
  await page.getByRole('checkbox', { name: /Only_Entities/ }).click()
  await expect.element(page.getByText('2 not in m10')).not.toBeInTheDocument()
  // The copies don't work in one event
  await expect.element(page.getByRole('checkbox', { name: 'An event for each of 3' })).toBeChecked()
  await expect.element(page.getByText('5001 to 5003')).toBeVisible()
  const id = page.getByRole('textbox', { name: 'EMEVD_TemplatesTool_New_Id_Hint' })
  await id.fill('5000')
  await expect.element(page.getByText('Taken by another')).toBeVisible()
  await expect.element(button('EMEVD_TemplatesTool_Insert_Events')).toBeDisabled()
  await id.fill('6000')
  await button('EMEVD_TemplatesTool_Insert_Events').click()
  await vi.waitFor(() =>
    expect(sent('emevd/templates/insert-events')).toMatchObject([
      { id: 6000, perCopy: true, only: null, fills: [{ mode: 'Range', to: '1004' }] },
    ]),
  )
})

test('templates are saved and removed', async () => {
  const { page, sent, button } = await templates({ 'emevd/view': () => ({ ...panel, lines: [2, 3] }) })
  const name = page.getByRole('textbox', { name: 'EMEVD_TemplatesTool_Save_Name_Hint' })
  await expect.element(button('EMEVD_TemplatesTool_Save_Event')).toBeDisabled()
  await name.fill('My Boss')
  await expect.element(page.getByText('My Boss is there')).toBeVisible()
  await name.fill('New')
  await button('Save 2').click()
  await vi.waitFor(() => expect(sent('emevd/templates/save')).toEqual([{ view: 0, name: 'New', selected: true }]))
  await expect.element(button('New')).toHaveAttribute('aria-pressed', 'true')
  await expect.element(name).toHaveValue('')
  await button('My Boss').click()
  await expect.element(page.getByText('EMEVD_TemplatesTool_No_Fields')).toBeVisible()
  await button('EMEVD_TemplatesTool_Archive').click()
  await vi.waitFor(() => expect(sent('emevd/templates/archive')).toEqual([{ template: 8 }]))
  await expect.element(button('My Boss')).not.toBeInTheDocument()
})
