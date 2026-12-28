import { readFileSync } from 'node:fs'
import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

const project = editorProject({
  name: 'param-organization',
  editor: 'param',
  files: '../../crates/ed-param/tests/fixtures/param_fields_project',
  game: 7,
  enables: { EnableParamEditor: true },
})

test('the open Param list follows project categories, row filters and saved groups of pins', async ({ page }) => {
  test.setTimeout(180_000)
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await project.open(page)
  const params = project.panel(page, 'params')
  const rows = project.panel(page, 'rows')
  const tools = page.locator('[data-panel^="param/tools"]')
  const tool = tools.getByRole('combobox', { name: 'The tool to show' })
  const button = (name: string) => tools.getByRole('button', { name, exact: true })
  const weapons = project.row(page, 'params', 'EquipParamWeapon')
  await expect(weapons).toHaveCount(1, { timeout: 30_000 })

  // The bundled Common category already shows this param. Add a second occurrence.
  await tool.click()
  await page.getByRole('option', { name: 'List Categories', exact: true }).click()
  await button('Create Category').click()
  const name = tools.getByRole('textbox', { name: 'Name (English)' })
  await name.fill('Arsenal')
  await name.press('Enter')
  await tools.getByRole('combobox', { name: /Add a param/ }).click()
  await page.getByRole('option', { name: 'EquipParamWeapon', exact: true }).click()
  await button('Save').click()
  await expect(params.getByText('Arsenal')).toBeVisible()
  await expect(weapons).toHaveCount(2)
  await weapons.last().click()
  await expect(params.getByRole('option', { selected: true }).filter({ hasText: 'EquipParamWeapon' })).toHaveCount(2)
  // The cursor remains on the second occurrence, even though both are selected.
  const active = await weapons.last().getAttribute('id')
  await expect(params.getByRole('listbox')).toHaveAttribute('aria-activedescendant', active ?? '')
  await page.keyboard.press('ArrowUp')
  await expect(project.row(page, 'params', 'ItemLotParam')).toHaveAttribute('aria-selected', 'true')
  await weapons.last().click()
  const first = project.row(page, 'rows', 'Kusabimaru')
  const second = project.row(page, 'rows', 'Mortal Blade (second)')
  await first.click()
  await second.click({ modifiers: ['ControlOrMeta'] })
  const search = rows.getByRole('search').getByRole('textbox')
  await search.fill('mortal')
  await expect(rows.getByText(/2 selected, 1 hidden/)).toBeVisible()
  await rows.getByRole('button', { name: 'Deselect hidden rows' }).click()
  await expect(rows.getByText(/selected, 1 hidden/)).toHaveCount(0)
  await search.fill('')
  await expect(first).toHaveAttribute('aria-selected', 'false')
  await expect(second).toHaveAttribute('aria-selected', 'true')
  await search.fill('!selected')
  await expect(second).toHaveCount(0)
  await first.click()
  await expect(second).toBeVisible()
  await expect(first).toHaveCount(0)
  await search.fill('')
  await expect(first).toHaveAttribute('aria-selected', 'true')
  await project.picture(page, 'categories')

  // Pinning from either heading acts on the underlying document.
  await weapons.last().click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'Pin', exact: true }).click()
  const pinned = params.getByRole('listbox', { name: 'Pinned Params' })
  await expect(pinned.getByText('EquipParamWeapon')).toBeVisible()
  await tool.click()
  await page.getByRole('option', { name: 'Pin Groups', exact: true }).click()
  const group = tools.getByRole('textbox', { name: /Enter the pin group name/ })
  await group.fill('Loadout')
  await group.press('Enter')
  await button('Create Param Pin Group').click()
  await expect(tools.getByText('Saved “Loadout”.')).toBeVisible()
  const path = project.path('.smithbox/Workflow/Pin Groups/Params/Loadout.json')
  expect(JSON.parse(readFileSync(path, 'utf8').replace(/^\uFEFF/, ''))).toEqual({
    Name: 'Loadout',
    Pins: ['EquipParamWeapon'],
  })
  await button('Clear Param Pins').click()
  await expect(pinned).toHaveCount(0)
  await button('Loadout').click()
  await button('Load pins').click()
  await expect(pinned.getByText('EquipParamWeapon')).toBeVisible()
  await tools.getByRole('checkbox', { name: 'Only Show Pinned Params' }).click()
  await expect(project.row(page, 'params', 'ItemLotParam')).toHaveCount(0)
  await expect(weapons).toHaveCount(1)
  await project.picture(page, 'pins')
  expect(problems).toEqual([])
})
