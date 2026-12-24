import { readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test, type Page } from '@playwright/test'
import { gparamProject } from './gparam'

// Taking fields and values from one place to another: the clipboard, a file and the tool
const project = gparamProject('script-gparam-transfer')

/** What the next dialog of the system gives. */
async function pick(page: Page, path: string) {
  const data = { name: 'test/answer-dialogs', project: null, args: [{ kind: 'Paths', paths: [path] }] }
  expect((await page.request.post(new URL('/api/call', page.url()).href, { data })).ok()).toBe(true)
}

test('a field is copied, exported, imported and applied again', async ({ page }) => {
  test.setTimeout(600_000)
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await project.open(page)
  const panel = (name: string) => project.panel(page, name)
  const row = (list: string, text: string) => project.row(page, list, text)
  const values = panel('values').getByRole('option')
  const button = (list: string, name: string) => panel(list).getByRole('button', { name, exact: true })

  // From one group to another with the keys
  await panel('files').getByRole('search').getByRole('textbox').fill('m11_00_0000|9999')
  await expect(button('files', 'Paste')).toBeDisabled()
  await row('files', 'm11_00_0000').click()
  await row('groups', 'Sea Waves').click()
  await row('fields', 'depth').click()
  await expect(values).toHaveCount(3)
  await page.keyboard.press('Control+c')
  await row('groups', 'colors').click()
  await expect(row('fields', 'depth')).toHaveCount(0)
  await page.keyboard.press('Control+v')
  await expect(row('fields', 'depth')).toHaveCount(1)
  await page.keyboard.press('Control+z')
  await expect(row('fields', 'depth')).toHaveCount(0)

  // To a file, whose text can be changed, and back with a look at what comes of it
  const file = join(project.folder(), 'depth.json')
  await row('groups', 'Sea Waves').click()
  await pick(page, file)
  await row('fields', 'depth').click({ button: 'right' })
  await project.picture(page, '1-menu')
  await page.getByRole('menuitem', { name: 'Export Field to File...' }).click()
  await expect.poll(() => readOr(file)).toContain('"Key": "depth"')
  writeFileSync(file, readFileSync(file, 'utf8').replace('"Value": 9', '"Value": 77'))
  await pick(page, file)
  await row('fields', 'depth').click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'Import from File...' }).click()
  const dialog = page.getByRole('dialog', { name: 'Import from File' })
  await expect(dialog.getByRole('status')).toBeVisible()
  await project.picture(page, '2-import')
  await dialog.getByRole('button', { name: 'Paste', exact: true }).click()
  await expect(dialog).toHaveCount(0)
  await expect(values.nth(0).getByRole('textbox').nth(2)).toHaveValue('77')

  // The tool holds it for several targets
  const tools = page.locator('[data-panel^="gparam/tools"]')
  await tools.getByRole('combobox').first().click()
  await page.getByRole('option', { name: /Data Transfer/ }).click()
  await pick(page, file)
  await tools.getByRole('button', { name: 'Load from File...' }).click()
  await expect(tools.getByRole('listbox').getByRole('option')).toHaveCount(1)
  await row('groups', 'colors').click()
  await expect(tools.getByRole('status')).toBeVisible()
  await project.picture(page, '3-tool')
  await tools.getByRole('button', { name: 'Apply', exact: true }).click()
  await expect(row('fields', 'depth')).toHaveCount(1)
  expect(problems).toEqual([])
})

const readOr = (file: string) => {
  try {
    return readFileSync(file, 'utf8')
  } catch {
    return ''
  }
}
