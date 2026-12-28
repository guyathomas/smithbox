import { createHash } from 'node:crypto'
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { startHeadless } from './headless'

let folder: string
let server: ReturnType<typeof startHeadless> | undefined
let url: string

test.beforeAll(async () => {
  test.setTimeout(600_000)
  folder = mkdtempSync(join(tmpdir(), 'havok-dev-tools-'))
  for (const dir of ['game/map/mapstudio', 'output', 'data', 'assets/File Dictionaries']) {
    mkdirSync(join(folder, dir), { recursive: true })
  }
  writeFileSync(join(folder, 'game/map/mapstudio/sample.msb.dcx'), 'synthetic')
  writeFileSync(
    join(folder, 'assets/File Dictionaries/ER-File-Dictionary.json'),
    JSON.stringify({
      Entries: [
        { Path: '/map/mapstudio/sample.msb.dcx', Filename: 'sample', Extension: 'msb', Folder: '/map/mapstudio' },
      ],
    }),
  )
  server = startHeadless(join(folder, 'data'), false)
  url = await server.address
})

test.afterAll(async () => {
  await server?.stop()
  if (folder) rmSync(folder, { recursive: true, force: true })
})

test('opens the developer tools without a project, exports the C# world map and validates a separate read-only source', async ({
  page,
}) => {
  test.setTimeout(360_000)
  const issues: string[] = []
  page.on('pageerror', (error) => issues.push(error.message))
  const button = (name: string) => page.getByRole('button', { name, exact: true })
  const field = (name: string) => page.getByRole('textbox', { name, exact: true })
  const choose = async (name: string) => {
    await page.getByRole('combobox', { name: /^Developer Panel/ }).click()
    await page.getByRole('option', { name, exact: true }).click()
  }
  await page.goto(url + '/index.html')
  await expect(button('New Project').first()).toBeVisible({ timeout: 60_000 })
  await expect(button('Developer Panel')).toHaveCount(0)
  await button('Settings').click()
  const enabled = page.getByRole('checkbox', { name: 'Enable Developer Tools', exact: true })
  await enabled.click()
  await button('Project Editor').click()
  await button('Developer Panel').click()
  await field('Output Folder').fill(join(folder, 'output'))
  await field('Output Folder').press('Enter')
  await choose('World Map Generator')
  await page.getByRole('checkbox', { name: 'Generate DLC Map' }).click()
  await button('Generate Map').click()
  const output = join(folder, 'output/layout_export.txt')
  await expect.poll(() => existsSync(output)).toBe(true)
  const oracle = JSON.parse(
    readFileSync(join(import.meta.dirname, '../../crates/ed-tools/tests/fixtures/developer/exports.json'), 'utf8'),
  )
  expect(createHash('sha256').update(readFileSync(output)).digest('hex').toUpperCase()).toBe(oracle.Layouts[1].Hash)
  await choose('Developer Kit')
  await field('Data Folder').fill(join(folder, 'assets'))
  await field('Data Folder').press('Enter')
  await field('Elden Ring').fill(join(folder, 'game'))
  await field('Elden Ring').press('Enter')
  await button('Generate Projects').click()
  await button('Validate file dictionary').click()
  const checked = join(folder, 'output/validated_file_dictionary.json')
  await expect.poll(() => existsSync(checked), { timeout: 30_000 }).toBe(true)
  expect(JSON.parse(readFileSync(checked, 'utf8')).Entries[0].Validated).toBe(true)
  expect(readFileSync(join(folder, 'game/map/mapstudio/sample.msb.dcx'), 'utf8')).toBe('synthetic')
  if (process.env.SCREENSHOTS) await page.screenshot({ path: join(process.env.SCREENSHOTS, 'developer-kit.png') })
  await button('Close sources').click()
  await expect(button('Validate file dictionary')).toHaveCount(0)
  expect(issues).toEqual([])
})
