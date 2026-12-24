import { readFileSync } from 'node:fs'
import { expect, test } from '@playwright/test'
import { gparamProject } from './gparam'

// From a search in all files to the values that Mass Edit changes in them
const project = gparamProject('script-gparam-search-massedit')

test('finding values and changing them all', async ({ page }) => {
  test.setTimeout(600_000)
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await project.open(page)
  const panel = (name: string) => project.panel(page, name)
  const row = (list: string, text: string) => project.row(page, list, text)
  const values = panel('values').getByRole('option')
  const field = (at: number, column: number) => values.nth(at).getByRole('textbox').nth(column)

  // From the menu of a field to the search
  await panel('files').getByRole('search').getByRole('textbox').fill('m11_00_0000|9999')
  await row('files', 'm11_00_0000').click()
  await row('groups', 'Sea Waves').click()
  await row('fields', 'depth').click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'Quick Target' }).hover()
  await page.getByRole('menuitem', { name: 'Target in Global Search' }).click()
  const tools = page.locator('[data-panel^="gparam/tools"]')
  await expect(tools.getByRole('textbox', { name: 'Field' })).toHaveValue('depth')
  await tools.getByRole('button', { name: 'Search', exact: true }).click()
  await expect(tools.getByRole('status')).toBeVisible()
  await project.picture(page, '1-search')

  // A result opens what it is about
  await row('groups', 'colors').click()
  await tools.getByRole('listbox').getByRole('option').first().click()
  await expect(values).toHaveCount(3)
  await expect(field(1, 1)).toHaveValue('6.5')
  const depth = await field(1, 2).inputValue()
  const more = String(Number(depth) + 10)

  // The same in Mass Edit, but the values
  await tools.getByRole('button', { name: 'Send to Mass Edit' }).click()
  await expect(tools.getByRole('status')).toBeVisible()
  await tools.getByRole('combobox', { name: /^Target/ }).click()
  await page.getByRole('option', { name: 'Values', exact: true }).click()
  await tools.getByRole('button', { name: 'Find', exact: true }).click()
  await expect(tools.getByRole('listbox').getByRole('option').first()).toBeVisible()
  await project.picture(page, '2-matches')
  await tools.getByRole('tab', { name: 'Edit' }).click()
  await tools.getByRole('combobox', { name: /^Pick a field/i }).click()
  await page.getByRole('option', { name: 'Value', exact: true }).click()
  await tools.getByRole('combobox', { name: /^What the step does/ }).click()
  await page.getByRole('option', { name: /^Add/ }).click()
  await tools.getByRole('textbox', { name: 'Value...' }).fill('10')
  await page.keyboard.press('Tab')
  const apply = tools.getByRole('button', { name: 'Apply', exact: true })
  await expect(apply).toBeEnabled()
  await project.picture(page, '3-changes')
  await apply.click()
  await expect(field(1, 2)).toHaveValue(more)
  await expect(row('files', 'm11_00_0000*')).toBeVisible()
  await project.picture(page, '4-applied')

  // One step back for all of them
  await row('fields', 'depth').click()
  await page.keyboard.press('Control+z')
  await expect(field(1, 2)).toHaveValue(depth)

  const file = project.path('m11_00_0000.gparam.dcx')
  const before = readFileSync(file)
  await page.keyboard.press('Control+y')
  await expect(field(1, 2)).toHaveValue(more)
  await page.keyboard.press('Control+s')
  await expect.poll(() => readFileSync(file).equals(before)).toBe(false)
  expect(problems).toEqual([])
})
