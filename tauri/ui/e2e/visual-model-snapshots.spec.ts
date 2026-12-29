import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

const project = editorProject({
  name: 'visual-model-snapshots',
  editor: 'model',
  files: '../../crates/ed-model/tests/fixtures/ui_project',
  game: 7,
  enables: { EnableModelEditor: true },
})
test.use({ actionTimeout: 120_000 })

test('enable the snapshot tool and capture one available model in the Sekiro set', async ({ page }) => {
  test.setTimeout(600_000)
  // Our generated BND4 has uncompressed, fixed-length names. Give a
  // copy the name of the first model in the bundled Sekiro set.
  const chr = join(project.folder(), 'game/chr')
  const data = readFileSync(join(chr, 'c1000.chrbnd.dcx'))
  const name = Buffer.from('c1000', 'utf16le')
  for (let offset = data.indexOf(name); offset >= 0; offset = data.indexOf(name, offset + name.length)) {
    data.write('c5080', offset, 'utf16le')
  }
  writeFileSync(join(chr, 'c5080.chrbnd.dcx'), data)
  const errors: string[] = []
  page.on('pageerror', (e) => errors.push(e.message))
  await page.setViewportSize({ width: 2260, height: 1270 })
  await project.open(page)
  const tools = page.locator('[data-panel^="model/tools"]')
  const snapshots = tools.getByRole('navigation').getByRole('button', { name: 'Render Snapshots', exact: true })
  await expect(project.row(page, 'files', 'c1000')).toBeVisible({ timeout: 120_000 })
  await expect(snapshots).toHaveCount(0)
  await page.locator('nav.rail').getByRole('button', { name: 'Settings', exact: true }).click()
  const enabled = page.getByRole('checkbox', { name: 'Enable Developer Tools', exact: true })
  await enabled.click()
  await expect(enabled).toBeChecked()
  await page.locator('[data-rail=model]').click()
  await snapshots.click()
  const output = join(project.folder(), 'snapshots')
  const field = tools.getByRole('textbox', { name: 'Output Folder' })
  await field.fill(output)
  await field.press('Enter')
  await tools.getByRole('button', { name: 'Capture Snapshot Set' }).click()
  const folder = join(output, 'SDT', 'Current')
  const manifest = join(folder, 'manifest.json')
  await expect.poll(() => existsSync(manifest), { timeout: 360_000 }).toBe(true)
  const results = JSON.parse(readFileSync(manifest, 'utf8')).Results
  expect(results[0]).toMatchObject({ Image: 'c5080.png', Outcome: 'ok' })
  const image = readFileSync(join(folder, 'c5080.png'))
  expect([image.readUInt32BE(16), image.readUInt32BE(20)]).toEqual([768, 768])
  // A missing model should appear in the report without discarding the
  // successful image or preventing later entries from being attempted.
  expect(results.length).toBeGreaterThan(1)
  await expect(tools.getByText(/^Captured 1 of/)).toBeVisible()
  await project.picture(page, 'report')
  expect(errors).toEqual([])
})
