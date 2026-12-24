import { readFileSync } from 'node:fs'
import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

// The path of a user through the Text Editor, from the project to the saved file. The files are made by
// crates/ed-text/tests/ui.rs
const project = editorProject({
  name: 'script-text-ui',
  editor: 'text',
  files: '../../crates/ed-text/tests/fixtures/ui_project',
  game: 5,
  enables: { EnableTextEditor: true },
})

test('from a project to the saved file', async ({ page }) => {
  test.setTimeout(600_000)
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await project.open(page)
  const panel = (name: string) => project.panel(page, name)
  const row = (list: string, text: string) => project.row(page, list, text)
  await expect(panel('files').getByText('Select a container to see its files.')).toBeVisible({ timeout: 30_000 })

  // Down to an entry, with the keyboard for the last step
  await row('containers', 'Item').click()
  await row('files', 'Weapons').click()
  const entries = panel('entries').getByRole('option')
  await expect(entries).toHaveCount(5)
  await row('entries', 'Dagger').click()
  const title = panel('contents').getByRole('textbox', { name: 'Title' })
  await expect(title).toHaveValue('Dagger')
  await expect(panel('contents').getByRole('textbox', { name: 'Description' })).toHaveValue(/Found in\nthe <font/)
  await panel('contents').getByRole('button', { name: 'Options for this panel.' }).click()
  await page.getByRole('menuitemcheckbox', { name: 'Show Reference Column' }).click()
  await page.keyboard.press('Escape')
  await expect(panel('contents').getByRole('note').getByText('fire')).toHaveCSS('color', 'rgb(255, 0, 0)')
  await project.picture(page, '1-entry')
  await entries.first().click()
  await page.keyboard.press('ArrowDown')
  await expect(title).toHaveValue('Blade')

  // Edit
  await title.fill('Long Blade')
  await panel('contents').getByRole('textbox', { name: 'Summary' }).click()
  await expect(row('entries', 'Long Blade')).toBeVisible()
  await expect(row('files', 'Weapons*')).toBeVisible()
  const id = panel('contents').getByRole('textbox', { name: 'ID' })
  await id.fill('1')
  await page.keyboard.press('Enter')
  await expect(panel('contents').getByRole('alert')).toBeVisible()
  await project.picture(page, '2-refused')
  await page.keyboard.press('Escape')

  // Duplicate, delete and undo
  await row('entries', 'Long Blade').click()
  await page.keyboard.press('Control+d')
  await expect(entries).toHaveCount(6)
  await page.keyboard.press('Control+a')
  await page.keyboard.press('Delete')
  const dialog = page.getByRole('dialog')
  await expect(dialog.getByText(/Delete 6 selected entries/)).toBeVisible()
  await project.picture(page, '3-delete')
  await dialog.getByRole('button', { name: 'Delete' }).click()
  await expect(entries).toHaveCount(0)
  await page.keyboard.press('Control+z')
  await expect(entries).toHaveCount(6)
  await page.keyboard.press('Control+z')
  await expect(entries).toHaveCount(5)

  // What the game has and the project doesn't
  await panel('entries').getByRole('button', { name: 'Options for this panel.' }).click()
  await page.getByRole('menuitemcheckbox', { name: 'Show Deleted Entries' }).click()
  await page.keyboard.press('Escape')
  await expect(row('entries', 'Axe')).toBeVisible()
  await project.picture(page, '4-deleted')
  await panel('entries').getByRole('button', { name: 'Restore All Listed (1)' }).click()
  await expect(row('entries', 'Axe')).toHaveCount(0)
  await panel('entries').getByRole('search').getByRole('textbox').fill('')
  await expect(entries).toHaveCount(6)

  // A series
  await row('entries', 'Axe').click()
  await page.keyboard.press('Insert')
  const tools = page.locator('[data-panel^="text/tools"]')
  await expect(tools.getByRole('textbox', { name: 'Title' })).toHaveValue('Axe')
  await project.picture(page, '5-creator')
  await tools.getByRole('button', { name: 'Create Entries' }).click()
  await expect(row('entries', 'Heavy Axe')).toBeVisible()

  // Save
  const file = project.path('msg/engus/item_dlc2.msgbnd.dcx')
  const before = readFileSync(file)
  await page.keyboard.press('Control+s')
  await expect(row('files', 'Weapons*')).toHaveCount(0)
  await expect.poll(() => readFileSync(file).equals(before)).toBe(false)
  expect(problems).toEqual([])
})
