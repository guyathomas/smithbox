import { expect, test } from 'vitest'
import { page } from 'vitest/browser'
import { render } from 'vitest-browser-svelte'
import { mockBackend } from '$lib/api/mock'
import { setTexts } from '$lib/kit'
import { newSettings, texts } from '$lib/settings/testing'
import type { Page } from '../../../bindings/ed-maptools/display'
import { l } from './actions'
import Grid from './Grid.svelte'

function setup() {
  setTexts(texts)
  const settings = newSettings()
  const mock = mockBackend({
    'settings/get': () => ({ MapEditor_DisplayGroups_Show_Unused: settings.MapEditor_DisplayGroups_Show_Unused }),
    'settings/set': ({ values }) => {
      Object.assign(settings, values)
      mock.emit({ kind: 'settings-changed', keys: Object.keys(values) })
      return null
    },
  })
  return settings
}

function show(edit: boolean, more: Partial<Page> = {}) {
  const data: Page = {
    stamp: { view: 0, instance: 1, generation: 1, maps: [], selection: [] },
    maps: [],
    sets: ['Main'],
    mode: 'Stored',
    loader: false,
    shown: [15],
    scope: null,
    drawn: [1, 0, 0, 0],
    ground: [0, 1, 0, 0],
    total: 2,
    hidden: 0,
    always: 0,
    selected: [],
    edit: 'Main',
    columns: [
      { total: 1, bits: [0, 0, 1, 0] },
      { total: 1, bits: [0, 0, 0, 0] },
    ],
    ...more,
  }
  return render(Grid, { page: data, edit, busy: false, send: async () => {} })
}

const unused = () => page.getByRole('checkbox', { name: l('Show_Unused'), exact: true })
const group = (index: number) => page.getByRole('checkbox', { name: l('Column_Shown') + ' ' + index, exact: true })

test('the View and Edit grids share the saved preference while Edit always lists groups held by its targets', async () => {
  const settings = setup()
  const view = await show(false)
  await expect.element(unused()).not.toHaveAttribute('aria-disabled', 'true')
  await expect.element(group(0)).toBeVisible()
  await expect.element(group(1)).toBeVisible()
  await expect.element(group(2)).not.toBeInTheDocument()
  await expect.element(group(3)).not.toBeInTheDocument()
  await unused().click()
  await expect.element(group(3)).toBeVisible()
  expect(settings.MapEditor_DisplayGroups_Show_Unused).toBe(true)
  await view.unmount()

  const edit = await show(true)
  await expect.element(group(3)).toBeVisible()
  await unused().click()
  await expect.element(group(3)).not.toBeInTheDocument()
  await expect.element(group(2)).toBeVisible()
  expect(settings.MapEditor_DisplayGroups_Show_Unused).toBe(false)
  await edit.unmount()
  await show(false)
  await expect.element(group(2)).not.toBeInTheDocument()
})

test('an empty grid explains how to reveal unused groups', async () => {
  setup()
  await show(false, { drawn: [0, 0, 0, 0], ground: [0, 0, 0, 0] })
  await expect.element(page.getByText(l('Empty_No_Groups'))).toBeVisible()
  await expect.element(unused()).not.toHaveAttribute('aria-disabled', 'true')
  await unused().click()
  await expect.element(group(0)).toBeVisible()
  await expect.element(page.getByText(l('Empty_No_Groups'))).not.toBeInTheDocument()
})
