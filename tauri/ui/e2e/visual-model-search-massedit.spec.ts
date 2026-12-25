import { existsSync } from 'node:fs'
import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

// From a search in all models to the objects that Mass Edit changes in them. The files are made by
// crates/ed-model/tests/ui_lists.rs
const project = editorProject({
  name: 'visual-model-search-massedit',
  editor: 'model',
  files: '../../crates/ed-model/tests/fixtures/ui_project',
  game: 7,
  enables: { EnableModelEditor: true },
})

test('finding objects and changing them all', async ({ page }) => {
  test.setTimeout(600_000)
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await page.setViewportSize({ width: 1720, height: 1000 })
  await project.open(page)
  const contents = project.panel(page, 'contents')
  const properties = project.panel(page, 'properties')
  const tools = page.locator('[data-panel^="model/tools"]')
  const button = (name: string) => tools.getByRole('button', { name, exact: true })
  const textbox = (name: string) => tools.getByRole('textbox', { name, exact: true })
  const results = tools.getByRole('listbox').getByRole('option')
  const choose = async (combo: RegExp, option: string | RegExp) => {
    await tools.getByRole('combobox', { name: combo }).click()
    await page.getByRole('option', { name: option, exact: true }).click()
  }

  await button('Search').first().click()
  await tools.getByRole('tab', { name: 'Global' }).click()
  await textbox('Object').fill('dummy')
  await textbox('Field').fill('ReferenceID')
  await textbox('Value').fill('100')
  await page.keyboard.press('Enter')
  // Two in each of the three models. The other files of the lists aren't in the test's folder
  await expect(results).toHaveCount(6, { timeout: 60_000 })
  await project.picture(page, '1-search')

  // A result opens the model it is in, and what is around the object
  await results.last().click()
  await expect(contents.getByRole('treeitem', { selected: true })).toBeVisible()
  await expect(results.last()).toHaveAttribute('aria-selected', 'true')
  const id = properties.locator('[data-path="ReferenceID"]').getByRole('textbox')
  await expect(id).toHaveValue('100')

  // The same in Mass Edit
  await button('Send to Mass Edit').click()
  await expect(tools.getByText('6 objects in 3 models')).toBeVisible({ timeout: 60_000 })
  await project.picture(page, '2-matches')
  await tools.getByRole('tab', { name: 'Edit' }).click()
  await choose(/^Pick a field/, 'ReferenceID')
  await choose(/^What the step does/, '+')
  await textbox('Value').fill('5')
  await page.keyboard.press('Tab')
  await expect(tools.getByText('6 changes to 6 objects in 3 models.')).toBeVisible()
  await expect(button('Apply')).toBeEnabled()
  await project.picture(page, '3-changes')
  await button('Apply').click()
  await expect(tools.getByText('Applied to 6 objects.')).toBeVisible()
  await expect(id).toHaveValue('105')
  await project.picture(page, '4-applied')

  // One step back in the model that is shown. The others are saved
  await contents.getByRole('treeitem', { selected: true }).click()
  await page.keyboard.press('Control+z')
  await expect(id).toHaveValue('100')
  const file = project.path('chr/c1000.chrbnd.dcx')
  expect(existsSync(file)).toBe(false)
  await page.getByRole('menuitem', { name: 'File', exact: true }).click()
  await page.getByRole('menuitem', { name: /^Save All/ }).click()
  await expect.poll(() => existsSync(file)).toBe(true)
  expect(problems).toEqual([])
})
