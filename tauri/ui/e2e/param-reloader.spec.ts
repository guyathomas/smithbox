import { cpSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { startHeadless } from './headless'

// A program of its own, with a project of Sekiro whose files are made by crates/ed-param/tests/param_fields.rs
const files = join(import.meta.dirname, '../../crates/ed-param/tests/fixtures/param_fields_project')
let folder: string
let server: ReturnType<typeof startHeadless> | undefined
let url: string

test.beforeAll(async () => {
  test.setTimeout(600_000)
  folder = mkdtempSync(join(tmpdir(), 'param-reloader-'))
  cpSync(files, folder, { recursive: true })
  mkdirSync(join(folder, 'data/Projects'), { recursive: true })
  const guid = '5d2c1f8a-0b7e-4e0c-9d39-61b1b7b90a06'
  const project = {
    ProjectGUID: guid,
    ProjectName: 'Prosthetics',
    ProjectType: 7,
    ProjectPath: join(folder, 'project'),
    DataPath: join(folder, 'game'),
    AutoSelect: true,
    EnableParamEditor: true,
  }
  writeFileSync(join(folder, `data/Projects/${guid}.json`), JSON.stringify(project))
  server = startHeadless(join(folder, 'data'))
  url = await server.address
})

test.afterAll(async () => {
  await server?.stop()
  if (folder) rmSync(folder, { recursive: true, force: true })
})

// The game is only there on Windows, so here the pages say why nothing can be sent
test('the reloader and what can be given', async ({ page }) => {
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  const picture = async (name: string) => {
    if (process.env.SCREENSHOTS) await page.screenshot({ path: join(process.env.SCREENSHOTS, `${name}.png`) })
  }
  await page.goto(url)
  await page.locator('[data-rail=param]').click()
  await page.getByRole('option', { name: 'EquipParamWeapon' }).click({ timeout: 30_000 })
  const tools = page.locator('[data-panel^="param/tools"]')
  const show = async (name: string) => {
    await page.getByRole('combobox', { name: 'The tool to show' }).click()
    await page.getByRole('option', { name, exact: true }).click()
  }
  await show('Game Memory: Reloader')
  await expect(tools.getByRole('button', { name: 'Reload All Params' })).toBeVisible()
  await picture('param-reloader')

  await show('Game Memory: Give to Player')
  await page.locator('[data-panel="param/rows@0"]').getByRole('option', { name: 'Kusabimaru' }).click()
  await expect(tools.getByText('Kusabimaru')).toBeVisible()
  await picture('param-give')
  expect(problems).toEqual([])
})
