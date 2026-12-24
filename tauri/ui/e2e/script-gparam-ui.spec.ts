import { existsSync, readFileSync } from 'node:fs'
import { expect, test } from '@playwright/test'
import { gparamProject } from './gparam'

// The path of a user through the GPARAM Editor, from the project to the saved file
const project = gparamProject('script-gparam-ui')

test('from a project to the saved file', async ({ page }) => {
  test.setTimeout(600_000)
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await project.open(page)
  const panel = (name: string) => project.panel(page, name)
  const row = (list: string, text: string) => project.row(page, list, text)
  await expect(panel('groups').getByText('Choose a file to see its groups.')).toBeVisible({ timeout: 30_000 })

  // Down to the values
  await panel('files').getByRole('search').getByRole('textbox').fill('m11_00_0000|9999')
  await expect(panel('files').getByRole('option')).toHaveCount(2)
  await row('files', 'm11_00_0000').click()
  await row('groups', 'Sea Waves').click()
  await row('fields', 'depth').click()
  const values = panel('values').getByRole('option')
  await expect(values).toHaveCount(3)
  const field = (at: number, column: number) => values.nth(at).getByRole('textbox').nth(column)
  await expect(field(1, 1)).toHaveValue('6.5')
  await expect(field(0, 2)).toHaveValue('9')
  await project.picture(page, '1-values')

  // Edit
  await field(0, 2).fill('42')
  await page.keyboard.press('Enter')
  await expect(row('files', 'm11_00_0000*')).toBeVisible()
  await field(1, 0).fill('x')
  await page.keyboard.press('Enter')
  await expect(values.nth(1).getByRole('alert')).toBeVisible()
  await project.picture(page, '2-refused')
  await page.keyboard.press('Escape')

  // Duplicate and delete
  await values.nth(2).getByText('Row 2').click()
  await page.keyboard.press('Control+d')
  await expect(values).toHaveCount(4)
  await expect(field(3, 0)).toHaveValue('11')
  await page.keyboard.press('Delete')
  await expect(values).toHaveCount(3)
  await page.keyboard.press('Control+z')
  await expect(values).toHaveCount(4)

  // Colours
  await row('groups', 'colors').click()
  await expect(panel('values').getByText('Choose a field to see its values.')).toBeVisible()
  await row('fields', 'floats').click()
  await expect(field(0, 2)).toHaveValue('128')
  await field(0, 3).fill('51')
  await page.keyboard.press('Enter')
  await expect(field(0, 3)).toHaveValue('51')
  await project.picture(page, '3-colours')

  // A missing group
  await panel('groups').getByRole('button', { name: 'Groups to Add' }).click()
  const dialog = page.getByRole('dialog')
  await dialog.getByRole('checkbox').nth(1).click()
  await project.picture(page, '4-add')
  await dialog.getByRole('button', { name: 'Add', exact: true }).click()
  await expect(panel('groups').getByRole('option')).toHaveCount(4)

  // Copy the file with what is unsaved, and delete the copy
  await row('files', 'm11_00_0000').click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'Copy As' }).click()
  await dialog.getByRole('textbox').fill('m11_00_7777')
  await dialog.getByRole('button', { name: 'Copy As' }).click()
  await expect(dialog).toHaveCount(0)
  await panel('files').getByRole('search').getByRole('textbox').fill('m11_00_0000|7777')
  await expect(row('files', 'm11_00_7777')).toHaveAttribute('aria-selected', 'true')
  await expect(panel('groups').getByRole('option')).toHaveCount(4)
  await panel('files').getByRole('button', { name: 'Delete' }).click()
  await dialog.getByRole('button', { name: 'Delete' }).click()
  await expect(row('files', 'm11_00_7777')).toHaveCount(0)
  expect(existsSync(project.path('m11_00_7777.gparam.dcx'))).toBe(false)

  // Save
  await row('files', 'm11_00_0000').click()
  await expect(panel('groups').getByRole('option')).toHaveCount(4)
  const file = project.path('m11_00_0000.gparam.dcx')
  const before = readFileSync(file)
  await page.keyboard.press('Control+s')
  await expect(row('files', 'm11_00_0000*')).toHaveCount(0)
  await expect.poll(() => readFileSync(file).equals(before)).toBe(false)
  expect(problems).toEqual([])
})
