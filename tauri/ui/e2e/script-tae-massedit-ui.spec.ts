import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

// The path of a user from a search to changing, adding and deleting events at once. The files are those of
// crates/ed-tae/tests/fixtures/tae_data/er.json, written by tests/ui.rs
const project = editorProject({
  name: 'script-tae-massedit-ui',
  editor: 'tae',
  files: '../../crates/ed-tae/tests/fixtures/ui_project',
  game: 8,
  enables: { EnableTimeActEditor: true },
})

test('many events at once', async ({ page }) => {
  test.setTimeout(600_000)
  await page.setViewportSize({ width: 1700, height: 1000 })
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await project.open(page)
  const row = (list: string, text: string) => project.row(page, list, text)
  const menu = (name: string | RegExp) => page.getByRole('menuitem', { name })
  const tools = page.locator('[data-panel^="tae/tools"]')
  const button = (name: string) => tools.getByRole('button', { name, exact: true })
  const tab = (name: string) => tools.getByRole('tab', { name, exact: true }).click()
  const status = tools.getByRole('status')
  const choose = async (combo: string, option: string | RegExp) => {
    await tools.getByRole('combobox', { name: new RegExp(`^${combo}: `) }).click()
    await page.getByRole('option', { name: option }).click()
  }

  await row('sources', 'c3000').click({ timeout: 30_000 })
  await row('time-acts', 'a001').click()
  await row('animations', 'a001_003000').click()

  // From a search
  await menu('Edit').click()
  await menu('History').click()
  await tools.getByRole('button', { name: 'Search', exact: true }).first().click()
  await tools.getByRole('textbox', { name: 'Event', exact: true }).fill('5')
  await page.keyboard.press('Enter')
  await expect(status).toContainText('results')
  await button('Send to Mass Edit').click()
  await expect(status).toContainText(/\d+ events in \d+ animations/)
  await project.picture(page, '1-found')

  // Steps, and what they do
  await tab('Edit')
  await choose('Pick a field...', 'Start and End Time')
  await tools.getByRole('textbox', { name: 'Frames' }).fill('3')
  await page.keyboard.press('Enter')
  await expect(status).toContainText(/changes to \d+ events/)
  await expect(tools.getByRole('listbox')).toContainText('->')
  await project.picture(page, '2-changes')
  await button('Apply').click()
  await expect(status).toContainText('Applied the edit')
  await expect(row('sources', 'c3000')).toContainText('*')
  await project.picture(page, '3-applied')

  // An event for each animation
  await tab('Find')
  await choose('Target', 'Animations')
  await button('Clear').click()
  await button('Find').click()
  await expect(status).toContainText(/^\s*\d+ animations/)
  await tab('Edit')
  await choose('Action', 'Create')
  await choose('New Event', /^\[1\] /)
  await expect(status).toContainText('events will be added')
  await project.picture(page, '4-create')
  await button('Create').click()
  await expect(status).toContainText('Added')

  // Copies, and deleting them
  await tab('Find')
  await button('Find').click()
  await tab('Edit')
  await choose('What to Create', 'Copies of the animations')
  await tools.getByRole('textbox', { name: 'ID Offset' }).fill('500')
  await page.keyboard.press('Enter')
  await expect(status).toContainText('will be copied')
  await expect(tools.getByRole('listbox')).toContainText('a001_003500')
  await project.picture(page, '5-copies')
  await button('Create').click()
  await expect(status).toContainText('copies')
  await expect(row('animations', 'a001_003500')).toBeVisible()
  await tab('Find')
  await tools.getByRole('textbox', { name: 'Animation' }).fill('3500')
  await button('Find').click()
  await expect(status).toContainText('1 animations')
  await tab('Edit')
  await choose('Action', 'Delete')
  await project.picture(page, '6-delete')
  await button('Delete').click()
  await page.getByRole('dialog').getByRole('button', { name: 'Delete', exact: true }).click()
  await expect(row('animations', 'a001_003500')).toHaveCount(0)
  expect(problems).toEqual([])
})
