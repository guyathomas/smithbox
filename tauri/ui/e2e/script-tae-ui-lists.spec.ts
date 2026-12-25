import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

// The path of a user through the lists of the Time Act Editor, from the project to the saved file. The files are those of
// crates/ed-tae/tests/fixtures/tae_data/er.json, written by tests/ui.rs
const project = editorProject({
  name: 'script-tae-ui-lists',
  editor: 'tae',
  files: '../../crates/ed-tae/tests/fixtures/ui_project',
  game: 8,
  enables: { EnableTimeActEditor: true },
})

test('from a project to the saved file', async ({ page }) => {
  test.setTimeout(600_000)
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await project.open(page)
  const panel = (name: string) => project.panel(page, name)
  const row = (list: string, text: string) => project.row(page, list, text)
  const menu = (name: string | RegExp) => page.getByRole('menuitem', { name })
  const box = page.getByRole('dialog')

  // From a source to an animation
  await row('sources', 'c3000').click({ timeout: 30_000 })
  await expect(panel('time-acts').getByRole('option')).toHaveCount(3)
  await row('time-acts', 'a000').click()
  await expect(panel('animations').getByRole('option')).toHaveCount(3)
  await row('animations', 'a000_003000').click()
  await expect(row('animations', 'a000_003000')).toHaveAttribute('aria-selected', 'true')
  await project.picture(page, '1-lists')

  // A copy with the keyboard, its ID, and back
  await page.keyboard.press('Control+d')
  await expect(row('animations', 'a000_003002')).toHaveAttribute('aria-selected', 'true')
  await expect(row('sources', 'c3000')).toContainText('*')
  await page.keyboard.press('F2')
  await box.getByRole('textbox').fill('3001')
  await expect(box.getByRole('alert')).toBeVisible()
  await box.getByRole('textbox').fill('3900')
  await expect(box.getByText('Becomes a000_003900')).toBeVisible()
  await project.picture(page, '2-change-id')
  await box.getByRole('button', { name: 'Change', exact: true }).click()
  await expect(row('animations', 'a000_003900')).toBeVisible()
  await expect(box).toHaveCount(0)

  // Copied into another time act
  await row('animations', 'a000_003900').click({ button: 'right' })
  await project.picture(page, '3-animation-menu')
  await menu(/^Copy/).click()
  await row('time-acts', 'a001').click()
  await expect(row('animations', 'a001_003000')).toBeVisible()
  await panel('animations')
    .getByRole('listbox')
    .click({ button: 'right', position: { x: 60, y: 300 } })
  await menu(/^Paste a000_003900/).click()
  await expect(panel('animations').getByRole('option')).toHaveCount(4)

  // Another name for a time act
  await row('time-acts', 'a002').click({ button: 'right' })
  await project.picture(page, '4-time-act-menu')
  await menu(/^Rename/).click()
  await box.getByRole('textbox').fill('a001')
  await expect(box.getByRole('alert')).toBeVisible()
  await box.getByRole('textbox').fill('a999')
  await expect(box.getByRole('alert')).toContainText('load')
  await box.getByRole('textbox').fill('a017')
  await box.getByRole('button', { name: 'Rename' }).click()
  await expect(row('time-acts', 'a017')).toBeVisible()
  await project.picture(page, '5-renamed')

  // The tools
  const tools = page.locator('[data-panel^="tae/tools"]')
  await menu('Edit').click()
  await menu('History').click()
  await expect(tools.getByText('Edits (4 of 4 applied)')).toBeVisible()
  await project.picture(page, '6-history')
  await tools.getByRole('button', { name: /Rename time act/ }).click()
  await expect(row('time-acts', 'a002')).toBeVisible()
  await tools.getByRole('button', { name: /Rename time act/ }).click()
  await expect(row('time-acts', 'a017')).toBeVisible()
  await page.getByRole('combobox', { name: /Tool/ }).first().click()
  await page.getByRole('option', { name: /: Search$/ }).click()
  await tools.getByRole('textbox', { name: 'Animation' }).fill('3005')
  await page.keyboard.press('Enter')
  await expect(tools.getByRole('status')).toContainText('results')
  await project.picture(page, '7-search')

  // The game check finds something in the made-up file beside its time acts
  await page.keyboard.press('Control+s')
  await page.getByRole('dialog', { name: 'Warning' }).getByRole('button', { name: 'Close' }).last().click()
  await expect(row('sources', 'c3000')).not.toContainText('*')
  await project.picture(page, '9-saved')
  expect(problems).toEqual([])
})
