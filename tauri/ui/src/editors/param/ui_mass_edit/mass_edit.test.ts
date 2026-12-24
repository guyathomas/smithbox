import { beforeEach, expect, test, vi } from 'vitest'
import { page as screen, userEvent, type Locator } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { ApiError, projectApi, type EventOf } from '$lib/api'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { fakeLists } from '$lib/kit/testing'
import type { MassEditHelp, MassEditResult } from '../../../bindings/ed-param/mass_edit_engine'
import type { MassEditStep, StructuredState } from '../../../bindings/ed-param/ui_mass_edit'
import Autofill from './Autofill.svelte'
import Panel from './Panel.test.svelte'
import { isSameQuery, newCondition, pageOf } from './state.svelte'
import { help } from './testing'

setTexts({
  PARAM_MassEdit_Current_Page: 'Page {0}',
  PARAM_StructuredMassEdit_Matches: '{0} rows found in {1} params.',
  PARAM_StructuredMassEdit_Matches_Filtered: '({0} shown)',
  PARAM_StructuredMassEdit_Changes_Summary: '{0} fields will change, in {1} rows of {2} params.',
  PARAM_StructuredMassEdit_Applied: 'Changed {0} fields.',
  PARAM_StructuredMassEdit_Deleted: 'Deleted {0} rows.',
  PARAM_StructuredMassEdit_Delete_Confirm: 'Delete {0} rows in {1} params?',
  PARAM_StructuredMassEdit_Scope_Active: 'Param: {0}',
  PARAM_StructuredMassEdit_Params_Count: '{0} params',
})

let view = 100
// What a view has is kept outside of its panel
beforeEach(() => void view++)

const success = (text: string): MassEditResult => ({ outcome: 'Success', text, changed: 1, params: [] })
const words = (name: string) => `PARAM_StructuredMassEdit_${name}`

async function setup(more: MockHandlers = {}) {
  const lists = fakeLists({
    'param/structured/matches': [
      { id: 11, cells: ['NpcParam  1  Wolf'] },
      { id: 12, cells: ['NpcParam  2  Dog'] },
    ],
    'param/structured/changes': [{ id: 21, cells: ['NpcParam  1  Wolf  hp: 5 -> 6'] }],
  })
  const settings: Record<string, unknown> = {
    ParamEditor_MassEdit_QuickCommands: ['clear;', 'selection: hp: + 1;', 'clearvars;'],
    ParamEditor_MassEdit_QuickCommands_PageCount: 2,
  }
  const state: StructuredState = {
    param: 'NpcParam',
    selected: 1,
    problem: null,
    found: null,
    plan: null,
    applied: null,
  }
  let id = 1
  const filled = ({ field, value }: MassEditStep) => field && value
  const mock = mockBackend({
    ...lists.handlers,
    'settings/get': () => settings,
    'settings/set': ({ values }) => {
      Object.assign(settings, values)
      mock.emit({ kind: 'settings-changed', keys: Object.keys(values) })
      return null
    },
    'param/mass-edit/help': () => help,
    'param/mass-edit/apply': ({ script }) => success(`Ran ${script}`),
    'param/mass-edit/preview': ({ script }) => success(`Would run ${script}`),
    'param/scripts/list': () => [
      { name: 'Merge', file: 'Merge', text: 'merge;' },
      { name: 'Project: Mine', file: 'Mine', text: 'mine;' },
    ],
    'param/scripts/save': ({ name }) => `/project/${name}.txt`,
    'param/scripts/folder': () => '/project',
    'platform/open-folder': () => null,
    'param/views': () => [
      { view: 0, active: false, shown: null },
      { view, active: true, shown: null },
    ],
    'param/structured/state': () => state,
    'param/structured/params': () => ['Bullet', 'NpcParam', 'NpcThinkParam'],
    'param/structured/fields': () => ({
      fields: [
        { field: 'hp', label: 'hp (Health)', kind: 'Number', typeName: 'UInt32' },
        { field: 'mp', label: 'mp', kind: 'Number', typeName: 'Int32' },
        { field: 'Name', label: 'Name', kind: 'Text', typeName: 'String' },
        { field: 'pad', label: 'pad', kind: 'Unsupported', typeName: 'Byte[]' },
      ],
      operators: [
        ['Number', ['Set', 'Add', 'SetRandom', 'CopyField']],
        ['Text', ['Set', 'Prefix', 'Replace', 'CopyField']],
        ['Unsupported', []],
      ],
    }),
    'param/structured/shown': () => 1,
    'param/structured/find': ({ query }) => {
      const found = { id: id++, query, rows: 2, params: 1, stale: false }
      return Object.assign(state, { found, plan: null, applied: null })
    },
    'param/structured/clear': () => {
      Object.assign(state, { found: null, plan: null, applied: null, problem: null })
      return null
    },
    'param/structured/plan': ({ steps }) => {
      const skips = [{ reason: 'no field hp', count: 1 }]
      const plan = { id: id++, steps, changes: 1, rows: 1, params: 1, unchanged: 0, skipped: 1, skips }
      state.plan = steps.some(filled) ? plan : null
      return state
    },
    'param/structured/apply': () => {
      Object.assign(state, { plan: null, applied: { action: 'Edit', count: 1 } })
      state.found!.stale = true
      return state
    },
    'param/structured/delete': () => {
      Object.assign(state, { plan: null, applied: { action: 'Delete', count: 2 } })
      state.found!.stale = true
      return state
    },
    ...more,
  })
  const page = await render(Panel, { view })
  const sent = (name: string) => mock.calls.filter((call) => call.name === name).map((call) => call.args)
  const button = (name: string) => page.getByRole('button', { name, exact: true })
  const textbox = (name: string) => page.getByRole('textbox', { name, exact: true })
  const choose = async (combo: string, option: string, at = 0) => {
    await page
      .getByRole('combobox', { name: new RegExp(`^${combo}: `) })
      .nth(at)
      .click()
    await screen.getByRole('option', { name: option, exact: true }).click()
  }
  const output = () => page.getByRole('region', { name: 'PARAM_MassEdit_Header_Output' }).getByRole('status')
  return { mock, page, sent, state, settings, button, textbox, choose, output }
}

const input = 'PARAM_MassEdit_Header_Input'

test('a script is run and shown again when the panel comes back', async () => {
  const { page, button, textbox, output, sent } = await setup()
  await textbox(input).fill('selection: hp: = 1;')
  await button('PARAM_MassEdit_Action_Preview_Script').click()
  await expect.element(output()).toHaveTextContent('Would run selection: hp: = 1;')
  await button('PARAM_MassEdit_Action_Apply_Script').click()
  await expect.element(output()).toHaveTextContent('Ran selection: hp: = 1;')
  expect(sent('param/mass-edit/apply')).toEqual([{ view, script: 'selection: hp: = 1;' }])

  await page.unmount()
  const again = await render(Panel, { view })
  await expect.element(again.getByRole('textbox', { name: input })).toHaveValue('selection: hp: = 1;')
  await expect.element(again.getByText('Ran selection: hp: = 1;')).toBeVisible()
  await again.getByRole('button', { name: 'PARAM_MassEdit_Action_Clear_Script' }).click()
  await expect.element(again.getByRole('textbox', { name: input })).toHaveValue('')
})

test('a script that fails says why', async () => {
  const { button, output, mock } = await setup({
    'param/mass-edit/apply': () => ({ ...success('Unknown (line 1)'), outcome: 'ParseError' }),
  })
  await button('PARAM_MassEdit_Action_Apply_Script').click()
  await expect.element(output()).toHaveTextContent('Unknown (line 1)')
  mock.use({
    'param/mass-edit/apply': () => {
      throw new ApiError({ code: 'Refused', message: 'Saving', details: null })
    },
  })
  await button('PARAM_MassEdit_Action_Apply_Script').click()
  await expect.element(output()).toHaveTextContent('Saving')
})

test('quick commands: run, add, remove, filter and pages', async () => {
  const { page, button, textbox, output, settings } = await setup()
  await button('selection: hp: + 1').click()
  await expect.element(output()).toHaveTextContent('Ran selection: hp: + 1;')
  await expect.element(button('clearvars')).not.toBeInTheDocument()
  await button('PARAM_MassEdit_Page_Forward').click()
  await expect.element(page.getByText('Page 2')).toBeVisible()
  await expect.element(button('clearvars')).toBeVisible()

  await button('PARAM_MassEdit_Quick_Command_Remove').click()
  await vi.waitFor(() => expect(settings.ParamEditor_MassEdit_QuickCommands).toEqual(['clear;', 'selection: hp: + 1;']))
  await textbox(input).fill('clearall;')
  await button('PARAM_MassEdit_Action_Add_Quick_Command').click()
  await vi.waitFor(() => expect(settings.ParamEditor_MassEdit_QuickCommands).toHaveLength(3))
  await textbox('PARAM_MassEdit_Quick_Commands_Filter').fill('clear')
  await expect.element(button('clearall')).toBeVisible()
  await expect.element(button('selection: hp: + 1')).not.toBeInTheDocument()

  await textbox('PARAM_MassEdit_Page_Count_TT').fill('0')
  await userEvent.keyboard('{Enter}')
  await textbox('PARAM_MassEdit_Page_Count_TT').fill('5')
  await userEvent.keyboard('{Enter}')
  await vi.waitFor(() => expect(settings.ParamEditor_MassEdit_QuickCommands_PageCount).toBe(5))
})

test('an entry that is removed leaves the focus to the next', async () => {
  const { page, button, choose } = await setup()
  const command = page.getByRole('region', { name: 'PARAM_MassEdit_Header_Quick_Commands' })
  const remove = command.getByRole('button', { name: 'PARAM_MassEdit_Quick_Command_Remove' })
  const press = async (button: Locator) => {
    await expect.element(button).toBeVisible()
    button.element().focus()
    await userEvent.keyboard('{Enter}')
  }
  await press(remove.nth(1))
  await expect.element(button('clearvars')).toBeVisible()
  await expect.element(remove.nth(1)).toHaveFocus()
  await press(remove.nth(1))
  await expect.element(button('clearvars')).not.toBeInTheDocument()
  await expect.element(remove).toHaveFocus()
  await press(remove)
  await expect.element(command.getByRole('button')).toHaveFocus()

  await page.getByRole('tab', { name: 'PARAM_MassEdit_Tab_Structured' }).click()
  const add = button(words('Condition_Add'))
  await add.click()
  await choose(words('Pick_Field'), 'mp')
  await add.click()
  await press(button(words('Condition_Remove_TT')).first())
  await expect.element(page.getByRole('combobox', { name: 'mp' })).not.toBeInTheDocument()
  await expect.element(button(words('Condition_Remove_TT'))).toHaveFocus()
  await userEvent.keyboard('{Enter}')
  await expect.element(add).toHaveFocus()
})

test('a template is loaded, edited and saved under another name', async () => {
  const { page, button, textbox, choose, sent, mock } = await setup()
  await choose('PARAM_MassEdit_Header_Templates', 'Project: Mine')
  await button('PARAM_MassEdit_Action_Load_Script').click()
  await expect.element(textbox(input)).toHaveValue('mine;')

  await page.getByRole('tab', { name: 'PARAM_MassEdit_Tab_Templates' }).click()
  await button('PARAM_MassEdit_Action_Edit_Template_Script').click()
  await expect.element(textbox('PARAM_MassEdit_Header_Template_Contents')).toHaveValue('mine;')
  await expect.element(textbox('PARAM_MassEdit_Input_New_Template')).toHaveValue('Mine')
  mock.use({
    'param/scripts/save': () => {
      throw new ApiError({ code: 'Invalid', message: 'It exists', details: null })
    },
  })
  await button('PARAM_MassEdit_Action_Save_Script').click()
  await expect.element(page.getByText('It exists')).toBeVisible()
  mock.use({ 'param/scripts/save': () => '/project/Other.txt' })
  await textbox('PARAM_MassEdit_Input_New_Template').fill('Other')
  const lists = sent('param/scripts/list').length
  await button('PARAM_MassEdit_Action_Save_Script').click()
  await vi.waitFor(() => expect(sent('param/scripts/save').at(-1)).toEqual({ name: 'Other', text: 'mine;' }))
  await vi.waitFor(() => expect(sent('param/scripts/list')).toHaveLength(lists + 1))
  await expect.element(page.getByRole('alert')).not.toBeInTheDocument()

  await button('PARAM_MassEdit_Action_Open_Template_Folder').click()
  await vi.waitFor(() => expect(sent('platform/open-folder')).toEqual(['/project']))
  await button('PARAM_MassEdit_Action_Clear_Script').click()
  await expect.element(textbox('PARAM_MassEdit_Input_New_Template')).toHaveValue('')
})

test('the autofill menu writes a command step by step', async () => {
  const { page, button, textbox } = await setup()
  await textbox(input).fill('clear;')
  await button('PARAM_MassEdit_AutoFill_Add_Command').click()
  const menu = page.getByRole('dialog', { name: 'PARAM_MassEdit_AutoFill_Add_Command' })
  const inMenu = (name: string) => menu.getByRole('button', { name, exact: true })
  // Nothing was copied, and there are no params of others
  await expect.element(inMenu('selection')).toBeVisible()
  await expect.element(inMenu('clipboard')).not.toBeInTheDocument()
  await expect.element(inMenu('auxmodified')).not.toBeInTheDocument()

  const params = menu.getByRole('region', { name: 'PARAM_MassEdit_AutoFill_Select_Params' })
  await params.getByRole('checkbox', { name: 'PARAM_MassEdit_AutoFill_InvertSelection' }).click()
  await params.getByRole('textbox', { name: 'param: param name' }).fill('Npc.*')
  await params.getByRole('button', { name: 'param', exact: true }).click()
  await expect.element(menu.getByText('!param Npc.*:')).toBeVisible()
  // One needs a value first
  await inMenu('id').click({ force: true })
  await inMenu('$').first().click()
  await page.getByRole('menuitem', { name: 'speed (3)' }).click()
  await inMenu('id').click()
  await menu.getByRole('textbox', { name: 'PARAM_MassEdit_AutoFill_DefaultFilter: field name' }).fill('hp')
  await inMenu('PARAM_MassEdit_AutoFill_DefaultFilter').click()
  await expect.element(menu.getByText('!param Npc.*: id $speed: hp:')).toBeVisible()

  // The way back keeps what was filled in
  await inMenu('PARAM_MassEdit_AutoFill_Back').click()
  await expect
    .element(menu.getByRole('textbox', { name: 'PARAM_MassEdit_AutoFill_DefaultFilter: field name' }))
    .toHaveValue('hp')
  await inMenu('PARAM_MassEdit_AutoFill_DefaultFilter').click()
  await menu.getByRole('button', { name: 'PARAM_MassEdit_AutoFill_Fill_Argument', exact: false }).first().click()
  const argument = menu.getByRole('dialog', { name: '=: new value' })
  await argument.getByRole('textbox', { name: 'field: field name' }).fill('mp')
  await expect.element(menu.getByRole('textbox', { name: '=: new value' })).toHaveValue('')
  await argument.getByRole('button', { name: 'field', exact: true }).click()
  await expect.element(menu.getByRole('textbox', { name: '=: new value' })).toHaveValue('field mp')
  await inMenu('=').click()
  await expect.element(menu).not.toBeInTheDocument()
  await expect.element(textbox(input)).toHaveValue('clear;!param Npc.*: id $speed: hp: = field mp;')

  // The next command begins with what was filled in. Behind a comment it gets a line of its own
  await textbox(input).fill('clear; ## note')
  await button('PARAM_MassEdit_AutoFill_Add_Command').click()
  await expect.element(params.getByRole('textbox', { name: 'param: param name' })).toHaveValue('Npc.*')
  await expect.element(params.getByRole('checkbox', { name: 'PARAM_MassEdit_AutoFill_InvertSelection' })).toBeChecked()
  await inMenu('clear').click()
  await expect.element(textbox(input)).toHaveValue('clear; ## note\nclear;')
})

test('Escape takes back a text or closes one menu', async () => {
  let give = (_: MassEditHelp) => {}
  const { page, button } = await setup({
    'param/mass-edit/help': () => new Promise<MassEditHelp>((resolve) => (give = resolve)),
  })
  const arrow = button('PARAM_MassEdit_AutoFill_Add_Command')
  const menu = page.getByRole('dialog', { name: 'PARAM_MassEdit_AutoFill_Add_Command' })
  await arrow.click()
  await expect.element(menu.getByText('KIT_Loading')).toBeVisible()
  await userEvent.keyboard('{Escape}')
  await expect.element(menu).not.toBeInTheDocument()
  await expect.element(arrow).toHaveFocus()

  await arrow.click()
  give(help)
  await menu.getByRole('button', { name: 'selection' }).click()
  await menu.getByRole('textbox', { name: 'copyN: count' }).fill('7')
  await userEvent.keyboard('{Escape}')
  await expect.element(menu.getByRole('textbox', { name: 'copyN: count' })).toHaveValue('')
  await menu.getByRole('textbox', { name: 'PARAM_MassEdit_AutoFill_DefaultFilter: field name' }).fill('hp')
  await menu.getByRole('button', { name: 'PARAM_MassEdit_AutoFill_DefaultFilter' }).click()
  await menu.getByRole('button', { name: 'PARAM_MassEdit_AutoFill_Fill_Argument' }).first().click()
  const argument = menu.getByRole('dialog', { name: '=: new value' })
  await expect.element(argument).toBeVisible()
  await userEvent.keyboard('{Escape}')
  await expect.element(argument).not.toBeInTheDocument()
  await expect.element(menu.getByText('selection: hp:')).toBeVisible()
})

test('the autofill of a search bar gives one search', async () => {
  const mock = mockBackend({ 'param/mass-edit/help': () => ({ ...help, others: ['Other'] }) })
  const onfill = vi.fn()
  const page = await render(Autofill, { api: projectApi(1), part: 'Params', onfill })
  const button = (name: string) => page.getByRole('button', { name, exact: true })
  await button('PARAM_MassEdit_AutoFill_Select_Params').click()
  await page.getByRole('checkbox', { name: 'PARAM_MassEdit_AutoFill_AddCondition' }).click()
  await button('modified').click()
  await page.getByRole('textbox', { name: 'auxmodified: project' }).fill('Other')
  await button('auxmodified').click()
  expect(onfill.mock.calls).toEqual([['modified && auxmodified Other', '']])

  mock.use({
    'param/mass-edit/help': () => {
      throw new ApiError({ code: 'Refused', message: 'Not now', details: null })
    },
  })
  await button('PARAM_MassEdit_AutoFill_Select_Params').click()
  await expect.element(page.getByText('Not now')).toBeVisible()
})

/** Opens the structured page. */
async function structured(more: MockHandlers = {}) {
  const all = await setup(more)
  await all.page.getByRole('tab', { name: 'PARAM_MassEdit_Tab_Structured' }).click()
  await expect.element(all.button(words('Find'))).toBeVisible()
  return all
}

test('rows are found with every input, and other inputs make them stale', async () => {
  const { page, button, textbox, choose, sent, state } = await structured()
  await expect.element(page.getByText('Param: NpcParam')).toBeVisible()
  await choose(words('Scope_Header'), words('Scope_Chosen_Params'))
  await expect.element(page.getByText(words('Scope_No_Chosen'))).toBeVisible()
  await button(words('Find')).click({ force: true })
  expect(sent('param/structured/find')).toEqual([])

  await button(words('Params_None')).click()
  await expect.element(textbox(words('Params_Filter_Hint'))).toHaveFocus()
  await userEvent.keyboard('npc + !think')
  await expect.element(page.getByRole('checkbox', { name: 'NpcThinkParam' })).not.toBeInTheDocument()
  await page.getByRole('checkbox', { name: 'NpcParam' }).click()
  await userEvent.keyboard('{Escape}')
  await textbox(words('IDs')).fill('1-10')
  await textbox(words('Name')).fill('o')
  await button(words('Condition_Add')).click()
  await choose(words('Pick_Field'), 'hp (Health)')
  await choose(words('Comparison'), words('Comparison_Between'))
  await textbox(words('Value_Low_Hint')).fill('1')
  await textbox(words('Value_High_Hint')).fill('9')
  await page.getByRole('checkbox', { name: words('Exact_Name') }).click()
  await button(words('Find')).click()
  await expect.element(page.getByText('2 rows found in 1 params.')).toBeVisible()
  const conditions = [{ field: 'hp', comparison: 'Between', value: '1', value2: '9' }]
  const filter = { ids: '1-10', name: 'o', exactName: true, modifiedOnly: false, conditions }
  expect(sent('param/structured/find')).toEqual([
    { view, query: { scope: 'ChosenParams', params: ['NpcParam'], filter } },
  ])

  // A field keeps its name when the page was gone
  await page.getByRole('tab', { name: words('Tab_Edit') }).click()
  await page.getByRole('tab', { name: words('Tab_Find') }).click()
  await expect.element(page.getByRole('combobox', { name: `${words('Pick_Field')}: hp (Health)` })).toBeVisible()

  await page.getByRole('option', { name: 'NpcParam 2 Dog' }).click()
  await vi.waitFor(() => expect(sent('list/select')).toHaveLength(1))
  await expect.element(page.getByText(words('Matches_Stale'))).not.toBeInTheDocument()
  await textbox('KIT_Search').fill('dog')
  await expect.element(page.getByText('2 rows found in 1 params. (1 shown)')).toBeVisible()
  await vi.waitFor(() => expect(sent('list/refresh').at(-1)).toMatchObject({ args: { search: 'dog', found: 1 } }))

  await button(words('Condition_Remove_TT')).click()
  await expect.element(page.getByText(words('Matches_Stale'))).toBeVisible()
  await button(words('Clear')).click()
  await expect.element(textbox(words('IDs'))).toHaveValue('')
  await expect.element(page.getByText('2 rows found in 1 params.')).not.toBeInTheDocument()
  expect(state.found).toBeNull()
  // Where to look isn't an input to clear
  await expect.element(button('NpcParam')).toBeVisible()
})

test('a problem is shown, and there has to be a param', async () => {
  const problem = 'The row IDs cannot be read'
  const { page, button, sent } = await structured({
    'param/structured/state': () => ({
      param: null,
      selected: 0,
      problem,
      found: null,
      plan: null,
      applied: null,
    }),
  })
  await expect.element(page.getByText(words('Scope_No_Param'))).toBeVisible()
  await expect.element(page.getByRole('alert')).toHaveTextContent(problem)
  await button(words('Find')).click({ force: true })
  expect(sent('param/structured/find')).toEqual([])
})

test('changes are planned, shown and applied', async () => {
  const { page, button, textbox, choose, sent, mock, state } = await structured()
  await page.getByRole('tab', { name: words('Tab_Edit') }).click()
  await expect.element(page.getByText(words('Edit_No_Matches'))).toBeVisible()
  await page.getByRole('tab', { name: words('Tab_Find') }).click()
  await button(words('Find')).click()
  await expect.element(page.getByText('2 rows found in 1 params.')).toBeVisible()
  await page.getByRole('tab', { name: words('Tab_Edit') }).click()
  await expect.element(page.getByText(words('Changes_No_Steps'))).toBeVisible()

  await page.getByRole('combobox', { name: words('Pick_Field'), exact: false }).click()
  await expect.element(screen.getByRole('option', { name: 'pad' })).not.toBeInTheDocument()
  await screen.getByRole('option', { name: 'hp (Health)' }).click()
  await choose(words('Operator'), words('Operator_Set_Random'))
  await textbox(words('Value_Low_Hint')).fill('1')
  await textbox(words('Value_High_Hint')).fill('2')
  // The second value isn't one for another operation, and a field no value of one
  await choose(words('Operator'), words('Operator_Add'))
  await expect.element(textbox(words('Step_Value_Hint'))).toHaveValue('1')
  await expect.element(page.getByText('1 fields will change, in 1 rows of 1 params.')).toBeVisible()
  const step = { field: 'hp', operator: 'Add', value: '1', value2: '' }
  expect(sent('param/structured/plan').at(-1)).toEqual({ view, steps: [step] })
  await expect.element(page.getByRole('option', { name: 'NpcParam 1 Wolf hp: 5 -> 6' })).toBeVisible()
  await button('no field hp (1)').click()
  await vi.waitFor(() =>
    expect(sent('list/open').at(-1)).toMatchObject({ source: 'param/structured/matches', args: { skipped: 0 } }),
  )

  // Another field begins anew, with an operation that it can have
  await choose(words('Pick_Field'), 'Name')
  await expect.element(textbox(words('Step_Value_Hint'))).toHaveValue('')
  await expect
    .element(page.getByRole('combobox', { name: `${words('Operator')}: ${words('Operator_Set')}` }))
    .toBeVisible()
  await expect.element(button(words('Apply'))).not.toBeInTheDocument()
  await textbox(words('Step_Value_Hint')).fill('x')
  await userEvent.keyboard('{Tab}')

  state.found!.stale = true
  mock.emit({ kind: 'view-changed', project: 1, editor: 'param', view, change: 'Selection' })
  await expect.element(page.getByText(words('Changes_Stale'))).toBeVisible()
  await button(words('Apply')).click({ force: true })
  expect(sent('param/structured/apply')).toEqual([])
  state.found!.stale = false
  mock.emit({ kind: 'view-changed', project: 1, editor: 'param', view, change: 'Selection' })
  await expect.element(page.getByText(words('Changes_Stale'))).not.toBeInTheDocument()

  const plans = sent('param/structured/plan').length
  const plan = state.plan!.id
  await button(words('Apply')).click()
  await expect.element(page.getByText('Changed 1 fields.')).toBeVisible()
  await expect.element(page.getByText(words('Applied_Find_Again'))).toBeVisible()
  expect(sent('param/structured/apply')).toEqual([{ view, plan }])
  expect(sent('param/structured/plan')).toHaveLength(plans)
})

test('only the plan that is shown is applied, and once', async () => {
  const { page, button, textbox, choose, sent, mock, state } = await structured()
  await button(words('Find')).click()
  await expect.element(page.getByText('2 rows found in 1 params.')).toBeVisible()
  await page.getByRole('tab', { name: words('Tab_Edit') }).click()
  await choose(words('Pick_Field'), 'hp (Health)')
  const value = textbox(words('Step_Value_Hint'))
  const apply = button(words('Apply'))
  await value.fill('8')
  await userEvent.keyboard('{Tab}')
  await expect.element(apply).not.toHaveAttribute('aria-disabled')

  // Another value, taken back while its plan is made
  const go: (() => void)[] = []
  const waiting = () => new Promise<void>((resolve) => void go.push(resolve))
  mock.use({
    'param/structured/plan': async ({ steps }) => {
      await waiting()
      return Object.assign(state, { plan: { ...state.plan!, id: state.plan!.id + 1, steps } })
    },
    'param/structured/apply': async () => {
      await waiting()
      return Object.assign(state, { plan: null, applied: { action: 'Edit', count: 1 } })
    },
  })
  const { id } = state.plan!
  await value.fill('9')
  await userEvent.keyboard('{Tab}')
  await vi.waitFor(() => expect(go).toHaveLength(1))
  for (const text of ['7', '8']) {
    await value.fill(text)
    await userEvent.keyboard('{Tab}')
  }
  await expect.element(apply).toHaveAttribute('aria-disabled')
  await apply.click({ force: true })
  go[0]!()
  await vi.waitFor(() => expect(go).toHaveLength(2))
  await expect.element(apply).toHaveAttribute('aria-disabled')
  go[1]!()
  await expect.element(apply).not.toHaveAttribute('aria-disabled')
  const planned = sent('param/structured/plan').slice(-3) as { steps: MassEditStep[] }[]
  expect(planned.map(({ steps }) => steps[0]!.value)).toEqual(['8', '9', '8'])

  // The state is asked for again, but that takes its time
  mock.use({ 'param/structured/state': waiting as never })
  await apply.click()
  await apply.click({ force: true })
  go[2]!()
  await expect.element(page.getByText('Changed 1 fields.')).toBeVisible()
  await expect.element(apply).not.toBeInTheDocument()
  expect(sent('param/structured/apply')).toEqual([{ view, plan: id + 2 }])
})

test('steps that are not filled in are asked about once', async () => {
  const { page, button, sent, mock } = await structured()
  await button(words('Find')).click()
  await expect.element(page.getByText('2 rows found in 1 params.')).toBeVisible()
  await page.getByRole('tab', { name: words('Tab_Edit') }).click()
  await vi.waitFor(() => expect(sent('param/structured/plan')).toHaveLength(1))
  const states = sent('param/structured/state').length
  mock.emit({ kind: 'view-changed', project: 1, editor: 'param', view, change: 'Selection' })
  await vi.waitFor(() => expect(sent('param/structured/state').length).toBeGreaterThan(states))
  await button(words('Step_Add')).click()
  await vi.waitFor(() => expect(sent('param/structured/plan')).toHaveLength(2))
  await button(words('Step_Remove_TT')).first().click()
  await vi.waitFor(() => expect(sent('param/structured/plan')).toHaveLength(3))
})

test('rows are deleted only after a yes', async () => {
  const { page, button, choose, sent, mock, state } = await structured()
  await button(words('Find')).click()
  await expect.element(page.getByText('2 rows found in 1 params.')).toBeVisible()
  await page.getByRole('tab', { name: words('Tab_Edit') }).click()
  await choose(words('Action_Header'), words('Action_Delete_Name'))
  await button(words('Delete')).click()
  await expect.element(screen.getByText('Delete 2 rows in 1 params?')).toBeVisible()
  await screen.getByRole('button', { name: words('Cancel') }).click()
  await expect.element(screen.getByText('Delete 2 rows in 1 params?')).not.toBeInTheDocument()
  expect(sent('param/structured/delete')).toEqual([])
  await button(words('Delete')).click()
  await expect.element(screen.getByText('Delete 2 rows in 1 params?')).toBeVisible()
  // The yes is only for the rows that the question was about
  const { id } = state.found!
  state.found = { ...state.found!, id: 99, rows: 3 }
  mock.emit({ kind: 'view-changed', project: 1, editor: 'param', view, change: 'Selection' })
  await expect.element(page.getByText('3 rows found in 1 params.')).toBeInTheDocument()
  await screen
    .getByRole('dialog')
    .getByRole('button', { name: words('Delete'), exact: true })
    .click()
  await expect.element(page.getByText('Deleted 2 rows.')).toBeVisible()
  expect(sent('param/structured/delete')).toEqual([{ view, found: id }])
})

test('a view that is closed leaves nothing', async () => {
  const { page, mock, textbox } = await setup()
  await textbox(input).fill('clear;')
  await userEvent.keyboard('{Tab}')
  await page.unmount()
  expect(pageOf(1, view).input).toBe('clear;')
  mock.emit({ kind: 'view-changed', project: 1, editor: 'param', view, change: 'Closed' })
  expect(pageOf(1, view).input).toBe('')
})

test('the popup follows a link to the active view, and shares its script', async () => {
  const { mock, textbox, sent } = await setup()
  await import('./panels')
  const popup = screen.getByRole('dialog', { name: 'PARAM_MassEdit_Header' })
  const follow = (command: string) => mock.emit({ kind: 'navigate', project: 1, command })
  follow('param/menu/massEditRegexp')
  follow('param/menu/massEditRegex/selection: a/b: = 1;')
  const field = popup.getByRole('textbox', { name: 'PARAM_MassEdit_Menu_Input' })
  await expect.element(field).toHaveValue('selection: a/b: = 1;')
  await expect.element(field).toHaveFocus()
  // It waits for the user: a link never runs a script
  expect([...sent('param/mass-edit/apply'), ...sent('param/mass-edit/preview')]).toEqual([])
  await field.fill('selection: hp: = 2;')
  await popup.getByRole('button', { name: 'PARAM_MassEdit_Action_Submit' }).click()
  await expect.element(popup.getByText('Ran selection: hp: = 2;')).toBeVisible()
  expect(sent('param/mass-edit/apply')).toEqual([{ view, script: 'selection: hp: = 2;' }])

  // A press elsewhere closes it, and what was being typed stays
  await field.fill('selection: hp: = 3;')
  await textbox(input).click()
  await expect.element(popup).not.toBeInTheDocument()
  await expect.element(textbox(input)).toHaveValue('selection: hp: = 3;')
  follow('param/menu/massEditRegex')
  await expect.element(field).toHaveValue('selection: hp: = 3;')
  await userEvent.keyboard('{Escape}{Escape}')
  await expect.element(popup).not.toBeInTheDocument()

  // The text of a link takes the place of one that is being typed
  await textbox(input).fill('typing')
  follow('param/menu/massEditRegex/clear;')
  await expect.element(field).toHaveValue('clear;')
  await field.fill('typing')
  follow('param/menu/massEditRegex/clearvars;')
  await expect.element(field).toHaveValue('clearvars;')

  const projects = (...ids: number[]) =>
    mock.emit({ kind: 'projects-changed', open: ids.map((id) => ({ id })) } as EventOf<'projects-changed'>)
  projects(1, 2)
  await expect.element(popup).toBeVisible()
  projects(2)
  await expect.element(popup).not.toBeInTheDocument()
})

test('the menus of rows and fields open the popup, with the autofill menu or without', async () => {
  const { sent } = await setup()
  const { massEditField, massEditRows } = await import('./popup')
  const api = projectApi(1)
  const popup = screen.getByRole('dialog', { name: 'PARAM_MassEdit_Header' })
  const field = popup.getByRole('textbox', { name: 'PARAM_MassEdit_Menu_Input' })
  massEditRows(api, view, 'Palette')
  await expect.element(field).toHaveValue('selection: ')

  // A whole command is added to what is there
  massEditRows(api, view, 'Autofill')
  const menu = popup.getByRole('dialog', { name: 'PARAM_MassEdit_AutoFill_Add_Command' })
  await menu.getByRole('button', { name: 'clear', exact: true }).click()
  await expect.element(field).toHaveValue('selection: clear;')
  await expect.element(field).toHaveFocus()

  // One for a field takes its place, but only when it is complete
  massEditField(api, view, 'Autofill', 'a.b c')
  await expect.element(menu.getByText('selection: a\\.b\\sc:')).toBeVisible()
  await expect.element(menu.getByRole('button', { name: 'PARAM_MassEdit_AutoFill_Back' })).not.toBeInTheDocument()
  await userEvent.keyboard('{Escape}')
  await expect.element(menu).not.toBeInTheDocument()
  await expect.element(field).toHaveValue('selection: clear;')
  massEditField(api, view, 'Autofill', 'hp')
  await menu.getByRole('textbox', { name: '=: new value' }).fill('5')
  await menu.getByRole('button', { name: '=', exact: true }).click()
  await expect.element(field).toHaveValue('selection: hp: = 5;')
  massEditField(api, view, 'Palette', 'hp')
  await expect.element(field).toHaveValue('selection: hp: ')
  await userEvent.keyboard('{Escape}{Escape}')
  await expect.element(popup).not.toBeInTheDocument()

  massEditField(api, view, 'Add', 'mp')
  expect(pageOf(1, view).input).toBe('selection: hp: mp')
  pageOf(1, view).input = ''
  massEditField(api, view, 'Add', 'a b')
  expect(pageOf(1, view).input).toBe('selection: a\\sb: ')
  expect([...sent('param/mass-edit/apply'), ...sent('param/mass-edit/preview')]).toEqual([])
})

test('the shortcuts open the popup and apply the script', async () => {
  const { sent } = await setup()
  await import('./panels')
  const { shortcuts } = await import('$lib/shell/define')
  const run = (id: string) =>
    [...shortcuts.values()]
      .find((shortcut) => shortcut.id === id)!
      .run({ api: projectApi(1), editor: 'param', view, history: { editor: 'param', view: 0 } })
  const popup = screen.getByRole('dialog', { name: 'PARAM_MassEdit_Header' })
  await run('ParamEditor_View_Mass_Edit')
  await expect.element(popup).toBeVisible()
  await popup.getByRole('textbox', { name: 'PARAM_MassEdit_Menu_Input' }).fill('clear;')
  await popup.getByRole('button', { name: 'PARAM_MassEdit_Action_Preview_Script' }).click()
  await expect.element(popup.getByText('Would run clear;')).toBeVisible()
  await run('ParamEditor_Apply_Mass_Edit')
  await expect.element(popup.getByText('Ran clear;', { exact: true })).toBeVisible()
  expect(sent('param/mass-edit/apply')).toEqual([{ view, script: 'clear;' }])
  await userEvent.keyboard('{Escape}{Escape}')
  await expect.element(popup).not.toBeInTheDocument()
})

test('which searches are the same', () => {
  const filter = { ids: '', name: '', exactName: false, modifiedOnly: false, conditions: [] }
  const query = { scope: 'AllParams' as const, params: ['a', 'b'], filter }
  expect(isSameQuery(query, { ...query, params: [] })).toBe(true)
  const chosen = { ...query, scope: 'ChosenParams' as const }
  expect(isSameQuery(chosen, { ...chosen, params: ['b', 'a'] })).toBe(true)
  expect(isSameQuery(chosen, { ...chosen, params: ['a'] })).toBe(false)
  expect(isSameQuery(query, { ...query, filter: { ...filter, conditions: [newCondition()] } })).toBe(true)
  const condition = { ...newCondition(), field: 'hp' }
  expect(isSameQuery(query, { ...query, filter: { ...filter, conditions: [condition] } })).toBe(false)
})
