import { expect, test, vi } from 'vitest'
import { userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import type { EmevdCatalog, EmevdInstruction } from '../../../bindings/ed-emevd/emevd_core'
import type { EmevdMassEdit, EmevdMassEditState, EmevdSearchState } from '../../../bindings/ed-emevd/tools'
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
async function setup(which: 'search' | 'callers' | 'massEdit' | 'problems' | 'palette', more: MockHandlers = {}) {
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
