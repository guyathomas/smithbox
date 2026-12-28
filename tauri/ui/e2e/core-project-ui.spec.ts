import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, test, type APIRequestContext } from '@playwright/test'

let root: string
test.beforeAll(() => {
  root = mkdtempSync(join(tmpdir(), 'core-project-ui-'))
  for (const folder of ['Mod', 'Game']) mkdirSync(join(root, folder))
  writeFileSync(join(root, 'Mod', 'note.txt'), 'mine')
})
test.afterAll(() => rmSync(root, { recursive: true, force: true }))

/** What the user would choose in the next dialogs. */
async function answer(request: APIRequestContext, ...paths: string[]) {
  const args = paths.map((path) => ({ kind: 'Paths', paths: [path] }))
  const response = await request.post('/api/call', { data: { name: 'test/answer-dialogs', project: null, args } })
  expect(response.ok()).toBe(true)
}

test('a project is created, opened and removed', async ({ page, request }) => {
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await page.goto('/index.html')
  await page.getByRole('button', { name: 'New Project' }).first().click()

  await page.getByRole('combobox', { name: 'Project Type' }).click()
  await page.getByRole('option', { name: 'Dark Souls III' }).click()
  await answer(request, join(root, 'Game'), join(root, 'Mod'))
  await page.getByRole('button', { name: 'Select Data Directory' }).click()
  await page.getByRole('button', { name: 'Select Project Directory' }).click()
  await expect
    .poll(() => page.locator('input').evaluateAll((all) => all.map((one) => (one as HTMLInputElement).value)))
    .toEqual(expect.arrayContaining([join(root, 'Game'), join(root, 'Mod')]))
  // Without a name it takes the one of the folder
  await expect(page.getByPlaceholder('Mod', { exact: true })).toBeVisible()
  await page.getByRole('textbox', { name: 'Project Name' }).fill('From the browser')
  await page.getByRole('button', { name: 'Create and Load' }).click()

  const status = page.locator('header').getByRole('status')
  await expect(status).toHaveText('Loaded and selected', { timeout: 20_000 })
  await expect(page.locator('header strong')).toHaveText('From the browser')

  // It is still there after the page is loaded again
  await page.reload()
  await expect(page.locator('header strong')).toHaveText('From the browser')

  await page.getByRole('button', { name: 'Maintenance' }).click()
  const previous = join(root, 'Mod', 'note.txt.prev')
  const changed = join(root, 'Mod', 'map.bak')
  const newer = join(root, 'Mod', 'new.prev')
  writeFileSync(previous, 'previous')
  writeFileSync(changed, 'first')
  const cleanup = page.getByRole('button', { name: 'Delete Backup Files', exact: true })
  const question = page.getByRole('dialog')
  await cleanup.click()
  await expect(question).toContainText('note.txt.prev')
  await expect(question.getByRole('button', { name: 'Cancel' })).toBeFocused()
  await page.keyboard.press('Escape')
  await expect(question).toHaveCount(0)
  expect(readFileSync(previous, 'utf8')).toBe('previous')

  await cleanup.click()
  await expect(question).toContainText('map.bak')
  // A save elsewhere replaces one file with another of the same length while the question is open.
  writeFileSync(changed, 'other')
  writeFileSync(newer, 'new')
  await question.getByRole('button', { name: 'Delete Backup Files' }).click()
  await expect(page.getByText('1 deleted.', { exact: true })).toBeVisible()
  expect(existsSync(previous)).toBe(false)
  expect(readFileSync(changed, 'utf8')).toBe('other')
  expect(readFileSync(newer, 'utf8')).toBe('new')

  await page.getByRole('button', { name: 'Remove Project' }).click()
  await page.getByRole('dialog').getByRole('button', { name: 'Remove Project' }).click()
  await expect(page.getByText('From the browser', { exact: true })).toHaveCount(0)
  expect(existsSync(join(root, 'Mod', 'note.txt'))).toBe(true)
  expect(problems).toEqual([])
})
