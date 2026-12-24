import { expect, test, vi } from 'vitest'
import { userEvent } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { ApiError, projectApi } from '$lib/api'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import type {
  GeneratedRows,
  GeneratorInfusion,
  GeneratorPanel,
  GeneratorRule,
} from '../../../bindings/ed-param/weapon_generator'
import Page from '../finders_compare/Page.test.svelte'
import WeaponGenerator from './WeaponGenerator.svelte'

setTexts({
  PARAM_WeaponGenerator_Infusion_Label: '{0} (+{1}) {2} rules',
  PARAM_WeaponGenerator_Learn_Confirm: 'replaces {0}',
  PARAM_WeaponGenerator_Learn_Result: '{0} infusions of {1}, block {2}, {3} rules',
  PARAM_WeaponGenerator_Learn_None: 'none in {0}',
  PARAM_WeaponGenerator_Learn_Ignored: 'not {0}',
  PARAM_WeaponGenerator_Param_Missing: 'no {0} param',
  PARAM_WeaponGenerator_Plan: '{0} new for {1} and {2}',
  PARAM_WeaponGenerator_Plan_Overwrite: '{0} overwritten',
  PARAM_WeaponGenerator_Plan_Skip: '{0} skipped',
  PARAM_WeaponGenerator_Plan_Not_Base: '{0} no multiple of {1}',
  PARAM_WeaponGenerator_Result_Rows: 'added {0}, overwrote {1} for {2}',
  PARAM_WeaponGenerator_Result_Text: 'texts {0} {1}',
  PARAM_WeaponGenerator_Failure: '{0}: {1}: {2} ({3})',
  PARAM_WeaponGenerator_Summary_From: 'from {0}',
  PARAM_WeaponGenerator_Summary_Group: 'by {0} ({1})',
  PARAM_WeaponGenerator_Summary_Round: 'rounded',
  PARAM_WeaponGenerator_Summary_Fit: 'fits {0}%',
  PARAM_WeaponGenerator_Rule_Field_Unknown_TT: 'no field {0}',
  PARAM_WeaponGenerator_Group_Key_TT: 'key of {0}',
})

const rule: GeneratorRule = {
  id: 31,
  enabled: true,
  field: 'attackBaseFire',
  op: 'ScaleFrom',
  value: '0.5',
  sources: 'attackBasePhysics + nothing',
  groupField: 'wepType',
  groups: [{ id: 41, key: '3', value: '0.7' }],
  round: true,
  fit: 92,
  unknown: ['nothing'],
}
const heavy: GeneratorInfusion = {
  id: 21,
  enabled: true,
  name: 'Heavy',
  offset: 100,
  rowName: '{infusion} {name}',
  title: '{infusion} {name}',
  rules: [rule],
}
const panel: GeneratorPanel = {
  isLoaded: true,
  problem: null,
  param: 'EquipParamWeapon',
  hasParam: true,
  idBlock: 10000,
  upgrades: true,
  existing: 'Skip',
  hasTexts: true,
  texts: true,
  otherTexts: true,
  overwriteTexts: false,
  learnStats: false,
  statFields: 'correct*',
  groupFields: 'wepType',
  infusions: [heavy, { ...heavy, id: 22, name: 'Keen', offset: 200, enabled: false, rules: [] }],
  plan: { create: 2, existing: 1, bases: 3, ignored: 4 },
  version: 1,
  docs: [7],
}
const made: GeneratedRows = {
  added: 2,
  overwritten: 0,
  bases: 3,
  texts: { hasTitles: true, added: 4, changed: 1 },
  failures: [{ infusion: 'Heavy', field: 'weight', reason: 'out of range', rows: 2 }],
}

let project = 700

async function setup(more: MockHandlers = {}) {
  const id = ++project
  const mock = mockBackend({
    'param/weapon-generator/load': () => null,
    'param/weapon-generator/panel': () => panel,
    'param/weapon-generator/change': () => null,
    'param/weapon-generator/learn': () => ({ infusions: 6, rules: 40, bases: 9, idBlock: 1000, ignored: [500, 700] }),
    'param/weapon-generator/generate': () => made,
    'param/weapon-generator/params': () => ['EquipParamWeapon', 'Magic'],
    'param/weapon-generator/fields': () => [
      { value: 'weight', label: 'weight (Weight)' },
      { value: 'wepType', label: 'wepType' },
    ],
    ...more,
  })
  const view = await render(Page, { project: id, page: WeaponGenerator })
  const sent = (name: string) =>
    mock.calls.filter((call) => call.name === `param/weapon-generator/${name}`).map((call) => call.args)
  const changes = () => sent('change').map((args) => (args as { change: unknown }).change)
  const button = (name: string) => view.getByRole('button', { name, exact: true })
  return { mock, view, sent, changes, button, api: projectApi(id) }
}

test('the options are changed one by one', async () => {
  const { view, changes, sent } = await setup()
  const block = view.getByRole('textbox', { name: 'PARAM_WeaponGenerator_Id_Block' })
  await expect.element(block).toHaveValue('10000')
  expect(sent('load')).toHaveLength(1)
  await block.fill('1000')
  await userEvent.keyboard('{Enter}')
  await view.getByText('PARAM_WeaponGenerator_Upgrade_Rows').click()
  await view.getByText('PARAM_WeaponGenerator_Overwrite_Fmg').click()
  await vi.waitFor(() =>
    expect(changes()).toEqual([
      { kind: 'Options', idBlock: '1000' },
      { kind: 'Options', upgrades: false },
      { kind: 'Options', overwriteTexts: true },
    ]),
  )
  // The settings aren't a document, so the page asks for them itself
  expect(sent('panel').length).toBeGreaterThan(3)
  // Only for what is learned about damage
  await expect.element(view.getByRole('textbox', { name: 'PARAM_WeaponGenerator_Stat_Fields' })).not.toBeInTheDocument()
})

test('without titles there are no texts to make', async () => {
  const { view } = await setup({ 'param/weapon-generator/panel': () => ({ ...panel, hasTexts: false }) })
  for (const name of ['Generate_Fmg', 'Copy_Slots', 'Overwrite_Fmg']) {
    const box = view.getByRole('checkbox', { name: `PARAM_WeaponGenerator_${name}` })
    await expect.element(box).toHaveAttribute('aria-disabled', 'true')
  }
})

test('a rule shows where its value comes from', async () => {
  const { view, changes, button } = await setup()
  await button('Heavy (+100) 1 rules').click()
  const rules = view.getByRole('group', { name: 'attackBaseFire' })
  await expect
    .element(rules.getByText('from attackBasePhysics + nothing · by wepType (1) · rounded · fits 92%'))
    .toBeVisible()
  await expect.element(rules.getByText('no field nothing')).not.toBeInTheDocument()
  await rules.getByRole('button', { name: 'PARAM_WeaponGenerator_Rule_Details_TT' }).click()
  await expect.element(rules.getByText('no field nothing')).toBeVisible()
  await rules.getByRole('textbox', { name: 'key of wepType' }).fill('5')
  await userEvent.keyboard('{Enter}')
  await rules.getByRole('button', { name: 'PARAM_WeaponGenerator_Add_Group', exact: true }).click()
  await rules.getByRole('combobox', { name: /^PARAM_WeaponGenerator_Rule_Field:/ }).click()
  await view.getByRole('option', { name: 'weight (Weight)' }).click()
  await button('PARAM_WeaponGenerator_Add_Rule').click()
  await vi.waitFor(() =>
    expect(changes()).toEqual([
      { kind: 'Group', group: 41, key: '5' },
      { kind: 'AddGroup', rule: 31 },
      { kind: 'Rule', rule: 31, field: 'weight' },
      { kind: 'AddRule', infusion: 21 },
    ]),
  )
})

test('infusions move and go', async () => {
  const { view, changes } = await setup()
  const keen = view.getByRole('group', { name: 'Keen' })
  await expect.element(keen.getByRole('button', { name: 'PARAM_WeaponGenerator_Move_Down_TT' })).toBeDisabled()
  await keen.getByRole('button', { name: 'PARAM_WeaponGenerator_Move_Up_TT' }).click()
  await keen.getByRole('checkbox').click()
  await keen.getByRole('button', { name: 'PARAM_WeaponGenerator_Infusion_Remove_TT' }).click()
  await vi.waitFor(() =>
    expect(changes()).toEqual([
      { kind: 'MoveInfusion', infusion: 22, up: true },
      { kind: 'Infusion', infusion: 22, enabled: true },
      { kind: 'RemoveInfusion', infusion: 22 },
    ]),
  )
})

test('learning asks before it takes the place of infusions', async () => {
  const { view, sent, button } = await setup()
  await button('PARAM_WeaponGenerator_Learn').click()
  const dialog = view.getByRole('dialog').or(view.getByRole('alertdialog'))
  await expect.element(dialog.getByText('replaces 2')).toBeVisible()
  expect(sent('learn')).toHaveLength(0)
  await dialog.getByRole('button', { name: 'PARAM_WeaponGenerator_Learn_Replace' }).click()
  await expect.element(view.getByText('6 infusions of 9, block 1000, 40 rules')).toBeVisible()
  await expect.element(view.getByText('not 500, 700')).toBeVisible()
})

test('learning into an empty list needs no question', async () => {
  const nothing = { infusions: 0, rules: 0, bases: 0, idBlock: 10000, ignored: [] }
  const { view, button } = await setup({
    'param/weapon-generator/panel': () => ({ ...panel, infusions: [] }),
    'param/weapon-generator/learn': () => nothing,
  })
  await button('PARAM_WeaponGenerator_Learn').click()
  await expect.element(view.getByText('none in EquipParamWeapon')).toBeVisible()
})

test('what is made and what failed', async () => {
  const { view, sent, button } = await setup()
  await expect.element(view.getByText('2 new for 3 and 1')).toBeVisible()
  await expect.element(view.getByText('1 skipped')).toBeVisible()
  await expect.element(view.getByText('4 no multiple of 10000')).toBeVisible()
  await button('PARAM_WeaponGenerator_Generate').click()
  await expect.element(view.getByText('added 2, overwrote 0 for 3')).toBeVisible()
  await expect.element(view.getByText('texts 4 1')).toBeVisible()
  await expect.element(view.getByText('Heavy: weight: out of range (2)')).toBeVisible()
  expect(sent('generate')).toEqual([{ view: 0 }])
  await button('PARAM_WeaponGenerator_Clear_Result').click()
  await expect.element(view.getByText('texts 4 1')).not.toBeInTheDocument()
})

test('nothing is made when every row is there', async () => {
  let existing: GeneratorPanel['existing'] = 'Skip'
  const { view, button } = await setup({
    'param/weapon-generator/panel': () => ({ ...panel, existing, plan: { ...panel.plan!, create: 0 } }),
    'param/weapon-generator/change': () => ((existing = 'Overwrite'), null),
  })
  await expect.element(button('PARAM_WeaponGenerator_Generate')).toBeDisabled()
  await view.getByText('PARAM_WeaponGenerator_Upgrade_Rows').click()
  await expect.element(view.getByText('1 overwritten')).toBeVisible()
  await expect.element(button('PARAM_WeaponGenerator_Generate')).toBeEnabled()
})

test('failures are told', async () => {
  const { view, button } = await setup({
    'param/weapon-generator/panel': () => ({
      ...panel,
      param: 'Magic',
      hasParam: false,
      plan: null,
      problem: 'damaged',
    }),
    'param/weapon-generator/change': () => {
      throw new ApiError({ code: 'Conflict', message: 'another program', details: null })
    },
  })
  await expect.element(view.getByText('no Magic param')).toBeVisible()
  await expect.element(view.getByText('damaged')).toBeVisible()
  await expect.element(button('PARAM_WeaponGenerator_Learn')).toBeDisabled()
  await button('PARAM_WeaponGenerator_Add_Infusion').click()
  await expect.element(view.getByText('another program')).toBeVisible()
})
