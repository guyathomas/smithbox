import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test, type Page } from '@playwright/test'
import { editorProject } from './editor-project'

// What works on more than the selected entries: finding, replacing, exporting, importing and the other languages
const project = editorProject({
  name: 'script-text-tools',
  editor: 'text',
  files: '../../crates/ed-text/tests/fixtures/ui_project',
  game: 5,
  enables: { EnableTextEditor: true },
})

/** What the next dialog of the system gives. */
async function pick(page: Page, path: string) {
  const data = { name: 'test/answer-dialogs', project: null, args: [{ kind: 'Paths', paths: [path] }] }
  expect((await page.request.post(new URL('/api/call', page.url()).href, { data })).ok()).toBe(true)
}

test('texts are found, replaced, exported, imported and synced', async ({ page }) => {
  test.setTimeout(600_000)
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await project.open(page)
  const panel = (name: string) => project.panel(page, name)
  const row = (list: string, text: string) => project.row(page, list, text)
  const tools = page.locator('[data-panel^="text/tools"]')
  const button = (name: string) => tools.getByRole('button', { name, exact: true })
  const field = (name: string) => tools.getByRole('textbox', { name })
  const choose = async (tool: RegExp) => {
    await tools.getByRole('combobox').first().click()
    await page.getByRole('option', { name: tool }).click()
  }

  // Nothing is open yet: a result opens its container and file
  await choose(/: Global Search$/)
  await field('Search Filter').fill('blade')
  await page.keyboard.press('Enter')
  const results = tools.getByRole('listbox', { name: 'Results' }).getByRole('option')
  await expect(results).toHaveCount(4)
  await results.filter({ hasText: 'New Blade' }).click()
  await expect(panel('contents').getByRole('textbox', { name: 'Title' })).toHaveValue('New Blade')
  await project.picture(page, '1-search')

  // One of the results of a replacement is left out
  await choose(/: Mass Edit$/)
  await field('Search Filter').fill('(\\w+) [Bb]lade')
  await field('Replacement Term').fill('$1 Knife')
  await button('Preview Edit').click()
  const previews = tools.getByRole('listbox', { name: 'Preview List' }).getByRole('option')
  await expect(previews).toHaveCount(3)
  await previews.filter({ hasText: 'A long blade' }).getByRole('checkbox').click()
  await expect(tools.getByText('2 of 3 entries selected to change.')).toBeVisible()
  await project.picture(page, '2-replace')
  await button('Apply Replacement').click()
  await expect(row('entries', 'New Knife')).toBeVisible()

  // An export of what is new
  await row('files', 'Weapons').click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'Export Text', exact: true }).hover()
  await page.getByRole('menuitem', { name: 'Export Unique Text' }).click()
  const naming = page.getByRole('dialog', { name: 'Text Exporter' })
  await expect(naming.getByRole('textbox')).toHaveValue('item_dlc2-english-11-unique')
  await naming.getByRole('textbox').fill('mine')
  await naming.getByRole('button', { name: 'Export' }).click()
  await expect(naming).toHaveCount(0)
  const file = join(project.folder(), 'project/.smithbox/Workflow/Exported Text/mine.json')
  expect(readFileSync(file, 'utf8')).toContain('New Knife')

  // It comes back after a look at it
  await panel('entries').getByRole('option').first().click()
  await row('entries', 'New Knife').click()
  await page.keyboard.press('Delete')
  await expect(row('entries', 'New Knife')).toHaveCount(0)
  await choose(/: Data Transfer$/)
  await tools.getByRole('option', { name: /^mine/ }).click()
  await project.picture(page, '3-import')
  await button('Import Selected').click()
  const preview = page.getByRole('dialog', { name: 'Import Preview' })
  await expect(preview.getByText('1 added, 0 changed, 0 kept, 0 already identical.')).toBeVisible()
  await preview.getByRole('button', { name: /WeaponName|武器名/ }).click()
  await project.picture(page, '4-preview')
  await preview.getByRole('button', { name: 'Import', exact: true }).click()
  await expect(row('entries', 'New Knife')).toBeVisible()

  // The new one isn't there in French, until it is brought there
  await choose(/: Translation Coverage$/)
  await button('Run').click()
  await tools.getByRole('button', { name: /^French: 7 missing/ }).click()
  await tools.getByRole('button', { name: /Weapons: 3 missing/ }).click()
  await project.picture(page, '5-coverage')
  await choose(/: Language Sync$/)
  await tools.getByRole('checkbox', { name: 'French' }).click()
  await button('Sync').click()
  await expect(tools.getByText(/^Synced French item_dlc2 with English version: 1 entries added/)).toBeVisible()
  await project.picture(page, '6-sync')

  // All texts as files
  const dump = join(project.folder(), 'dump')
  await pick(page, dump)
  await page.getByRole('menuitem', { name: 'Tools', exact: true }).click()
  await project.picture(page, '7-menu')
  await page.getByRole('menuitem', { name: 'Text Dump...' }).click()
  await expect.poll(() => readOr(join(dump, 'msg/frafr/item_dlc2/11 - 武器名.fmg.txt'))).toContain('7;New Knife')
  expect(problems).toEqual([])
})

const readOr = (file: string) => {
  try {
    return readFileSync(file, 'utf8')
  } catch {
    return ''
  }
}
