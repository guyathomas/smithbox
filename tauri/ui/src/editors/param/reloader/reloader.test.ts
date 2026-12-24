import { expect, test, vi } from 'vitest'
import { render } from 'vitest-browser-svelte'
import type { Component } from 'svelte'
import { ApiError, projectApi } from '$lib/api'
import { mockBackend, type MockHandlers } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { shortcuts } from '$lib/shell/define'
import type { GiveItems, GivePanel, ReloaderPanel } from '../../../bindings/ed-param/reloader'
import Page from '../finders_compare/Page.test.svelte'
import Give from './Give.svelte'
import tools from './panels'
import Reloader from './Reloader.svelte'

setTexts({
  PARAM_Tools_Reloader_Result: '{0} params, {1} values',
  PARAM_Tools_ItemGib_Given: 'gave {0}',
  PARAM_Tools_ItemGib_Param_ID: '{0} ID',
  PARAM_Tools_ItemGib_Item_Selected_Count: 'all {0}',
  PARAM_Tools_ItemGib_Item_Designer_Active_Only: 'one of {0}',
  PARAM_Tools_ItemGib_Unsupported_Param: 'only {0}',
})

const reloader: ReloaderPanel = { isSupported: true, unavailable: null, param: 'NpcParam', version: 1, docs: [7] }
const sword: GiveItems = {
  params: ['EquipParamWeapon', 'EquipParamGoods'],
  hasParam: true,
  row: { row: 31, label: '1000 Dagger' },
  selected: 1,
  upgrades: 25,
  hasGem: true,
  hasDurability: false,
  designer: null,
}
const relic: GiveItems = {
  ...sword,
  selected: 2,
  upgrades: 0,
  hasGem: false,
  designer: { missing: null, slots: [{ field: 'effect1', name: 'Effect 1', pool: 900 }] },
}
const give: GivePanel = {
  unavailable: null,
  items: sword,
  spEffects: { param: 'SpEffectParam', hasParam: true, row: { row: 41, label: '77 Haste' } },
  version: 1,
  docs: [7],
}

let project = 800

async function setup(page: Component, more: MockHandlers = {}) {
  const id = ++project
  const mock = mockBackend({
    'game-link/state': () => ({ isAttached: false, status: 'no game', unavailable: null }) as never,
    'param/reloader/panel': () => reloader,
    'param/reloader/reload': () => ({ params: 2, fields: 5, problems: ['not NpcParam'] }),
    'param/give/panel': () => give,
    'param/give/gems': () => [{ value: '40', label: '40 Kick' }],
    'param/give/values': ({ any }) => [
      { value: '7000', label: '7000 Strong' },
      ...(any ? [{ value: '8000', label: '8000 Weak' }] : []),
    ],
    'param/give/items': () => 3,
    'param/give/sp-effect': () => 'it has 77',
    ...more,
  })
  const view = await render(Page, { project: id, page })
  const sent = (name: string) => mock.calls.filter((call) => call.name === `param/${name}`).map((call) => call.args)
  const button = (name: string) => view.getByRole('button', { name, exact: true })
  return { mock, view, sent, button, api: projectApi(id) }
}

const press = (id: string, api = projectApi(project)) =>
  [...shortcuts.values()]
    .find((shortcut) => shortcut.id === id)!
    .run({ api, editor: 'param', view: 0, history: { editor: 'param', view: 0 } })

test('one param or all of them are reloaded', async () => {
  const { view, sent, button } = await setup(Reloader)
  await button('PARAM_Tools_Reloader_Action_Reload_Individual').click()
  await expect.element(view.getByText('2 params, 5 values')).toBeVisible()
  await expect.element(view.getByText('not NpcParam')).toBeVisible()
  await button('PARAM_Tools_Reloader_Action_Reload_All').click()
  await vi.waitFor(() => expect(sent('reloader/reload')).toHaveLength(2))
  expect(press('ParamEditor_Reload_Selected_Param')).toBe(true)
  await vi.waitFor(() =>
    expect(sent('reloader/reload')).toEqual([
      { view: 0, all: false },
      { view: 0, all: true },
      { view: 0, all: false },
    ]),
  )
})

test('why nothing was reloaded', async () => {
  const message = 'eldenring.exe is not running'
  const refuse = () => Promise.reject(new ApiError({ code: 'Refused', message, details: null }))
  const { view, button } = await setup(Reloader, { 'param/reloader/reload': refuse })
  await button('PARAM_Tools_Reloader_Action_Reload_All').click()
  await expect.element(view.getByText(message)).toBeVisible()
  await expect.element(button('PARAM_Tools_Reloader_Action_Reload_All')).toBeEnabled()
})

test('without a param there is only the button for all of them', async () => {
  const { button } = await setup(Reloader, { 'param/reloader/panel': () => ({ ...reloader, param: null }) })
  const one = button('PARAM_Tools_Reloader_Action_Reload_Individual')
  await expect.element(one).toHaveAttribute('aria-disabled', 'true')
  await expect.element(button('PARAM_Tools_Reloader_Action_Reload_All')).not.toHaveAttribute('aria-disabled', 'true')
})

test('where no game can run there is nothing to press', async () => {
  const unavailable = 'only on Windows'
  const { button } = await setup(Reloader, { 'param/reloader/panel': () => ({ ...reloader, unavailable }) })
  await expect.element(button('PARAM_Tools_Reloader_Action_Reload_All')).toHaveAttribute('aria-disabled', 'true')
})

test('games without a reloader have neither its tools nor its keys', async () => {
  const none = { ...give, items: null, spEffects: null }
  const { api, sent } = await setup(Give, {
    'param/reloader/panel': () => ({ ...reloader, isSupported: false }),
    'param/give/panel': () => none,
  })
  expect(await tools['param/reloader'].available!(api)).toBe(false)
  expect(await tools['param/give'].available!(api)).toBe(false)
  // The first press comes before that is known
  press('ParamEditor_Reload_All_Params')
  await vi.waitFor(() => expect(press('ParamEditor_Reload_All_Params')).toBe(false))
  expect(sent('reloader/reload')).toEqual([])
})

test('a weapon with an Ash of War', async () => {
  const { view, sent, button } = await setup(Give)
  await expect.element(view.getByText('1000 Dagger')).toBeVisible()
  await view.getByRole('textbox', { name: 'PARAM_Tools_ItemGib_Number_of_Spawned_Items' }).fill('5000')
  // Another field takes the first one's value, and the button that of the last
  await view.getByRole('textbox', { name: 'PARAM_Tools_ItemGib_Reinforcement_Level' }).fill('7')
  await view.getByRole('combobox', { name: /^EquipParamGem ID/ }).click()
  await view.getByRole('option', { name: '40 Kick' }).click()
  await expect.element(view.getByRole('combobox', { name: /^EquipParamGem ID.*40 Kick/ })).toBeVisible()
  await button('PARAM_Tools_ItemGib_Action_Give_Item').click()
  await expect.element(view.getByText('gave 3')).toBeVisible()
  expect(sent('give/items')).toEqual([{ view: 0, quantity: 999, upgrade: 7, gem: 40, durability: -1, slots: [] }])
})

test('the effects of a relic', async () => {
  const { view, sent, button } = await setup(Give, { 'param/give/panel': () => ({ ...give, items: relic }) })
  await expect.element(view.getByText('all 2')).toBeVisible()
  const reset = button('PARAM_Tools_ItemGib_Action_Reset_Designer')
  await expect.element(reset).toHaveAttribute('aria-disabled', 'true')
  await view.getByRole('checkbox', { name: 'PARAM_Tools_ItemGib_Designer_Allow_Any' }).click()
  const slot = view.getByRole('combobox', { name: /^Effect 1/ })
  await slot.click()
  await view.getByRole('option', { name: '8000 Weak' }).click()
  await expect.element(view.getByText('one of 2')).toBeVisible()
  await button('PARAM_Tools_ItemGib_Action_Give_Item').click()
  await vi.waitFor(() => expect(sent('give/items')).toMatchObject([{ slots: [{ field: 'effect1', value: 8000 }] }]))
  await reset.click()
  await expect.element(view.getByRole('combobox', { name: /^Effect 1.*Designer_Random/ })).toBeVisible()
})

test('a SpEffect', async () => {
  const { view, button } = await setup(Give, { 'param/give/panel': () => ({ ...give, items: null }) })
  await expect.element(view.getByText('77 Haste')).toBeVisible()
  await button('PARAM_Tools_SpEffectGib_Action_Give').click()
  await expect.element(view.getByText('it has 77')).toBeVisible()
})

test('what to select first', async () => {
  const { view } = await setup(Give, {
    'param/give/panel': () => ({ ...give, items: { ...sword, hasParam: false, row: null } }),
  })
  await expect.element(view.getByText('only EquipParamWeapon, EquipParamGoods')).toBeVisible()
})
