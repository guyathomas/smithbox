import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

// Merging the texts of a mod into the project, and giving the new ones to the other language
const project = editorProject({
  name: 'script-text-merge',
  editor: 'text',
  files: '../../crates/ed-text/tests/fixtures/ui_project',
  game: 5,
  enables: { EnableTextEditor: true },
})

test('the texts of a mod are merged', async ({ page }) => {
  test.setTimeout(600_000)
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await project.open(page)
  const row = (list: string, text: string) => project.row(page, list, text)
  const tools = page.locator('[data-panel^="text/tools"]')
  const button = (name: string) => tools.getByRole('button', { name, exact: true })

  await tools.getByRole('combobox').first().click()
  await page.getByRole('option', { name: /: Merge$/ }).click()
  await tools.getByRole('radio', { name: 'Mod Folder' }).click()
  const paths = [join(project.folder(), 'mod/msg')]
  const data = { name: 'test/answer-dialogs', project: null, args: [{ kind: 'Paths', paths }] }
  expect((await page.request.post(new URL('/api/call', page.url()).href, { data })).ok()).toBe(true)
  await button('Select Mod Folder...').click()
  await tools.getByRole('radio', { name: 'Ask Each' }).click()
  await expect(tools.getByRole('radio', { name: 'Ask Each' })).toBeChecked()
  await button('Analyse').click()

  const changes = tools.getByRole('listbox', { name: /Weapons/ }).getByRole('option')
  await expect(changes).toHaveCount(4)
  await expect(button('Apply')).toHaveAttribute('aria-disabled', 'true')
  const conflict = changes.filter({ hasText: 'Claymore' })
  await conflict.getByText('Conflict').click()
  await expect(row('entries', 'Blade').first()).toBeVisible()
  await project.picture(page, '1-plan')
  const theirs = conflict.getByRole('radio', { name: 'Theirs' })
  await theirs.click()
  await expect(theirs).toBeChecked()
  const knife = changes.filter({ hasText: 'Knife' }).getByRole('checkbox')
  await knife.click()
  await expect(knife).not.toBeChecked()
  await button('Apply').click()

  await expect(row('entries', 'Claymore')).toBeVisible()
  await expect(row('entries', 'Bow')).toBeVisible()
  await expect(row('entries', 'Dagger')).toBeVisible()
  await expect(tools.getByText('The merge added 1 entries.')).toBeVisible()
  await project.picture(page, '2-applied')
  await button('Add to Other Languages').click()
  await expect(tools.getByText('Text Merge: added 1 entries to other languages.')).toBeVisible()

  // Each was one step
  await row('entries', 'Bow').click()
  await page.keyboard.press('ControlOrMeta+z')
  await page.keyboard.press('ControlOrMeta+z')
  await expect(row('entries', 'Bow')).toHaveCount(0)
  await expect(row('entries', 'Claymore')).toHaveCount(0)
  expect(problems).toEqual([])
})
