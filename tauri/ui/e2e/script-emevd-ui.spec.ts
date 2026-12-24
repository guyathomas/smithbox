import { readFileSync } from 'node:fs'
import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

// The path of a user through the EMEVD Editor, from the project to the saved file. The files are made by
// crates/ed-emevd/tests/ui.rs
const project = editorProject({
  name: 'script-emevd-ui',
  editor: 'emevd',
  files: '../../crates/ed-emevd/tests/fixtures/ui_project',
  game: 5,
  enables: { EnableEmevdEditor: true },
})

test('from a project to the saved file', async ({ page }) => {
  test.setTimeout(600_000)
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await project.open(page)
  const panel = (name: string) => project.panel(page, name)
  const row = (list: string, text: string) => project.row(page, list, text)
  const menu = (name: string) => page.getByRole('menuitem', { name })
  const properties = panel('properties')
  await expect(panel('events').getByText('Select a file.')).toBeVisible({ timeout: 30_000 })

  // A file that can't be read, and one that can
  await row('files', 'm20_00_00_00').click()
  await expect(panel('events').getByText('The file could not be read.')).toBeVisible()
  await row('files', 'm10_00_00_00').click()
  await expect(panel('events').getByRole('option')).toHaveCount(3)
  await row('events', '10002000').click()
  const blocks = panel('script').getByRole('option')
  await expect(panel('script').getByText('10 instructions, 1 parameters')).toBeVisible()
  await expect(panel('script').getByText('Else', { exact: true })).toBeVisible()
  await expect(properties.getByText('X0_4')).toBeVisible()
  await project.picture(page, '1-event')

  // A value in its box, and the same in the properties
  const flag = blocks.filter({ hasText: '71' })
  await flag.getByText('71').click()
  const box = page.getByRole('dialog')
  await box.getByRole('textbox').fill('0x48')
  await project.picture(page, '2-value')
  await page.keyboard.press('Enter')
  await page.keyboard.press('Escape')
  await expect(blocks.filter({ hasText: '72' })).toBeVisible()
  await expect(properties.locator('input').nth(0)).toBeVisible()
  await expect(row('files', 'm10_00_00_00*')).toBeVisible()

  // Down with the keyboard, a copy, and back
  await panel('script').getByRole('listbox').press('ArrowDown')
  await page.keyboard.press('Control+d')
  await expect(panel('script').getByText('13 instructions, 1 parameters')).toBeVisible()
  await page.keyboard.press('Control+z')
  await expect(panel('script').getByText('10 instructions, 1 parameters')).toBeVisible()

  // Wrapped in a new block, which is collapsed and opened
  await blocks.filter({ hasText: '4321[07]' }).click({ button: 'right' })
  await project.picture(page, '3-menu')
  await menu('Wrap In').click()
  await menu('Skip').click()
  await page.getByRole('menuitem', { name: '1000[03]' }).click()
  await expect(panel('script').getByText('11 instructions, 1 parameters')).toBeVisible()
  await panel('script').getByRole('button', { name: 'Collapse All Blocks' }).click()
  await expect(blocks.filter({ hasText: '4321[07]' })).toHaveCount(0)
  await project.picture(page, '4-collapsed')
  await panel('script').getByRole('button', { name: 'Expand All Blocks' }).click()

  // The search greys the others out
  const search = panel('script').getByRole('search').getByRole('textbox')
  await search.fill('4321')
  await expect(panel('script').getByText('1 matches')).toBeVisible()
  await search.press('Enter')
  await expect(blocks.filter({ hasText: '4321[07]' })).toHaveAttribute('aria-selected', 'true')
  await project.picture(page, '5-search')
  await search.fill('')
  await expect(panel('script').getByText('1 matches')).toHaveCount(0)

  // A comment
  await blocks.filter({ hasText: '4321[07]' }).click({ button: 'right' })
  await menu('Add Comment').click()
  const comment = panel('script').getByRole('textbox', { name: 'Edit Comment' })
  await expect(comment).toBeFocused()
  await comment.fill('Nobody knows')
  await blocks.first().click()
  await expect(panel('script').getByRole('button', { name: 'Nobody knows' })).toBeVisible()
  await project.picture(page, '6-comment')

  // A block to the top by dragging
  const from = (await blocks.filter({ hasText: '4321[07]' }).boundingBox())!
  const to = (await blocks.first().boundingBox())!
  await page.mouse.move(from.x + 60, from.y + 8)
  await page.mouse.down()
  await page.mouse.move(to.x + 60, to.y + 20, { steps: 5 })
  await project.picture(page, '7-drag')
  await page.mouse.up()
  await expect(blocks.nth(1)).toContainText('4321[07]')

  // To the event that a call starts, and back
  await row('events', '0').first().click()
  await expect(panel('script').getByText('Event 0', { exact: true })).toBeVisible()
  await blocks.filter({ hasText: '10002000' }).dblclick()
  await expect(panel('script').getByText('Event 10002000')).toBeVisible()
  await page.keyboard.press('Escape')
  await panel('script').getByRole('button', { name: 'Back' }).click()
  await expect(panel('script').getByText('Event 0', { exact: true })).toBeVisible()

  // Another ID, also in the call
  await row('events', '10002000').click()
  await row('events', '10002000').click({ button: 'right' })
  await menu('Change Event ID').click()
  const dialog = page.getByRole('dialog')
  await dialog.getByRole('textbox').fill('10002100')
  await expect(dialog.getByText('Event 10002100 already exists in this file.')).toBeVisible()
  await project.picture(page, '8-id')
  await dialog.getByRole('textbox').fill('10002050')
  await dialog.getByRole('button', { name: 'Apply' }).click()
  await expect(row('events', '10002050')).toBeVisible()
  await row('events', '10002050').click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'Alias' }).click()
  await page.getByRole('textbox', { name: 'Name' }).fill('Gate')
  await project.picture(page, '9-alias')
  await page.keyboard.press('Tab')
  await expect(row('events', 'Gate')).toBeVisible()
  await page.keyboard.press('Escape')
  await page.keyboard.press('Escape')

  // Save
  const path = project.path('event/m10_00_00_00.emevd.dcx')
  const before = readFileSync(path)
  await row('events', '10002050').click()
  await page.keyboard.press('Control+s')
  await expect(row('files', 'm10_00_00_00*')).toHaveCount(0)
  await expect.poll(() => readFileSync(path).equals(before)).toBe(false)
  expect(problems).toEqual([])
})
