import { readFileSync } from 'node:fs'
import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

// From a search in all maps to the objects that Mass Edit changes in them. The maps are made by crates/ed-map/tests/page.rs
const project = editorProject({
  name: 'map-query-massedit',
  editor: 'map',
  files: '../../crates/ed-map/tests/fixtures/page_project',
  game: 8,
  enables: { EnableMapEditor: true },
})

test('finding map objects and changing them all', async ({ page }) => {
  test.setTimeout(120_000)
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await page.setViewportSize({ width: 1720, height: 1200 })
  await project.open(page)
  const maps = project.panel(page, 'maps')
  const contents = project.panel(page, 'contents')
  const properties = project.panel(page, 'properties')
  const tools = page.locator('[data-panel^="map/tools"]')
  const tree = (name: RegExp) => contents.getByRole('treeitem', { name })
  const button = (name: string) => tools.getByRole('button', { name, exact: true })
  const textbox = (name: string) => tools.getByRole('textbox', { name, exact: true })
  const results = tools.getByRole('listbox').getByRole('option')
  const choose = async (combo: RegExp, option: string | RegExp) => {
    await tools.getByRole('combobox', { name: combo }).click()
    await page.locator('.kit-popup').getByRole('option', { name: option, exact: true }).click()
  }

  // The menu of a map puts it into the search of all maps
  await maps.getByRole('option', { name: /m10_00_00_00/ }).click({ button: 'right' })
  await page.getByRole('menuitem', { name: /^Add to Map Filter/ }).click()
  await expect(textbox('Map')).toHaveValue('m10_00_00_00')
  await textbox('Name').fill('c')
  await page.keyboard.press('Enter')
  await expect(results.first()).toBeVisible({ timeout: 30_000 })
  await project.picture(page, '1-search')

  // A result loads its map
  await results.filter({ hasText: 'c1000_9000' }).first().click()
  await expect(tree(/^\s*c1000_9000/)).toHaveAttribute('aria-selected', 'true', { timeout: 30_000 })

  // The menu of a field finds the objects with the same value
  await properties.locator('[data-path="ModelName"]').click({ button: 'right' })
  await page
    .locator('.kit-popup')
    .getByRole('menuitem', { name: /^Search/ })
    .click()
  await expect(textbox('Field')).toHaveValue('ModelName')
  await expect(textbox('Value')).toHaveValue('c1000')
  await expect(results).toHaveCount(1)
  await project.picture(page, '2-same-value')
  await button('Pick a field of the selected map object.').click()
  await expect(
    page
      .locator('.kit-popup')
      .getByText(/EntityID/)
      .first(),
  ).toBeVisible()
  await project.picture(page, '3-pick')
  await page.keyboard.press('Escape')

  // In a loaded map and in two that aren't
  await button('Mass Edit').click()
  await choose(/^Scope/, 'All Maps')
  await choose(/^Category/, 'Regions')
  await button('Find').click()
  await expect(tools.getByText('3 map objects. In 3 maps.')).toBeVisible({ timeout: 30_000 })
  await project.picture(page, '4-matches')
  await tools.getByRole('tab', { name: 'Edit' }).click()
  await choose(/^Pick a field/, /^Position/)
  await choose(/^Operation/, 'Add')
  await textbox('Value').fill('5')
  await page.keyboard.press('Tab')
  await expect(tools.getByText('3 changes to 3 map objects in 3 maps.')).toBeVisible()
  await project.picture(page, '5-changes')
  const file = project.path('map/mapstudio/m60_44_50_00.msb.dcx')
  const before = readFileSync(file)
  await button('Apply').click()
  const dialog = page.getByRole('alertdialog').or(page.getByRole('dialog'))
  await expect(dialog.getByText(/m60_44_50_00/)).toBeVisible()
  await project.picture(page, '6-question')
  await dialog.getByRole('button', { name: 'Cancel', exact: true }).click()
  await expect(dialog).toHaveCount(0)
  expect(readFileSync(file).equals(before)).toBe(true)
  await button('Apply').click()
  await dialog.getByRole('button', { name: 'Apply', exact: true }).click()
  await expect(tools.getByText('Wrote 2 unloaded maps to the project.')).toBeVisible({ timeout: 30_000 })
  expect(readFileSync(file).equals(before)).toBe(false)
  await project.picture(page, '7-applied')

  // The loaded one has a step to undo
  await tree(/^\s*Region/).dblclick()
  await tree(/^\s*Other/).dblclick()
  await tree(/^\s*first/).click()
  const x = properties.locator('[data-path="Position"]').getByRole('textbox').first()
  await expect(x).toHaveValue('5')
  await tree(/^\s*first/).click()
  await page.keyboard.press('Control+z')
  await expect(x).toHaveValue('0')
  expect(problems).toEqual([])
})
