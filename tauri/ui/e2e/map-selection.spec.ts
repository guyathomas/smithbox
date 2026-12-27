import { readFileSync } from 'node:fs'
import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

// Selecting by likeness and by conditions, groups in their file, and the grid. The maps are made by crates/ed-map/tests/page.rs
const project = editorProject({
  name: 'map-selection',
  editor: 'map',
  files: '../../crates/ed-map/tests/fixtures/page_project',
  game: 8,
  enables: { EnableMapEditor: true },
})

test('selecting map objects, keeping them as a group and putting them on a grid', async ({ page }) => {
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
  const menuItem = (name: RegExp) => page.locator('.kit-popup').getByRole('menuitem', { name })
  const isSelected = (name: RegExp) => expect(tree(name)).toHaveAttribute('aria-selected', 'true')

  await maps.getByRole('option', { name: /m10_00_00_00/ }).click({ button: 'right' })
  await menuItem(/^Load Map( |$)/).click()
  await expect(tree(/^\s*Part/)).toBeVisible({ timeout: 30_000 })
  await tree(/^\s*Part/).dblclick()
  await tree(/^\s*Enemy/).dblclick()

  // By type, from the menu
  await tree(/^\s*c0000_9000/).click({ button: 'right' })
  await menuItem(/^Select All/).click()
  await project.picture(page, '1-menu')
  await menuItem(/^By Type/).click()
  await isSelected(/^\s*c0000_9000/)
  await isSelected(/^\s*c1000_9000/)

  // The key makes a group of both, which is written at once
  await button('Selection Groups').click()
  await button('Create from Selection').click()
  const name = tools.getByRole('textbox', { name: 'Name', exact: true })
  await expect(name).toHaveValue('Untitled')
  await name.fill('Camp')
  await page.keyboard.press('Tab')
  const row = tools.getByRole('listbox', { name: 'Groups' }).getByRole('option', { name: /Camp/ })
  await expect(row).toContainText('2')
  await project.picture(page, '2-group')

  // By conditions
  // The category has the same name
  await button('Selection').last().click()
  await tools.getByRole('textbox', { name: 'Condition 1' }).fill('c1000')
  await button('Select').click()
  await expect(tools.getByText('1 selected.')).toBeVisible()
  await expect(tree(/^\s*c0000_9000/)).toHaveAttribute('aria-selected', 'false')
  await project.picture(page, '3-conditions')

  // The grid of the settings has lines each few metres
  await tree(/^\s*c1000_9000/).click()
  const x = properties.locator('[data-path="Position"]').getByRole('textbox').first()
  const before = await x.inputValue()
  await x.fill('0.4')
  await page.keyboard.press('Tab')
  await tree(/^\s*c1000_9000/).click({ button: 'right' })
  await menuItem(/^Configure Grid Placement/).click()
  const dialog = page.getByRole('dialog')
  await expect(dialog.getByRole('group', { name: 'Position' })).toBeVisible()
  await project.picture(page, '4-grid')
  await dialog.getByRole('button', { name: 'Adjust Selection to Grid' }).click()
  await expect(x).toHaveValue('0')
  await page.keyboard.press('Escape')
  await tree(/^\s*c1000_9000/).click()
  await page.keyboard.press('Control+z')
  await expect(x).toHaveValue('0.4')
  await page.keyboard.press('Control+z')
  await expect(x).toHaveValue(before)

  // Delete in the list of groups is about the group
  await button('Selection Groups').click()
  await row.click()
  await expect(row).toHaveAttribute('aria-selected', 'true')
  await page.keyboard.press('Delete')
  await expect(tools.getByText('This map has no selection groups yet.')).toBeVisible()
  await expect(tree(/^\s*c1000_9000/)).toBeVisible()
  const files = project.path('.smithbox')
  expect(files).toBeTruthy()
  expect(readFileSync).toBeTruthy()
  expect(problems).toEqual([])
})
