import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { test, expect } from '@playwright/test'
import { editorProject } from './editor-project'

// The generated Sekiro bank has two map pieces used five times, with
// one replacement in the project. No installed game or private files.
const project = editorProject({
  editor: 'gparam',
  name: 'script-gparam-viewport',
  game: 7,
  enables: { EnableGparamEditor: true, EnableMapEditor: true },
  files: '../../crates/ed-gparam/tests/fixtures/ui_project',
})
test.use({ actionTimeout: 120_000 })

test('load a GPARAM map, follow an edited field time and reload through the map picker', async ({ page }) => {
  test.setTimeout(600_000)
  const source = join(import.meta.dirname, '../../crates/ed-model/tests/fixtures/model_core/bank/sdt.json')
  const fixture = JSON.parse(readFileSync(source, 'utf8')) as { Files: Record<string, string> }
  for (const [path, bytes] of Object.entries(fixture.Files)) {
    if (!path.endsWith('.msb.dcx') && !path.endsWith('.mapbnd.dcx')) continue
    const dest = join(project.folder(), path)
    mkdirSync(dirname(dest), { recursive: true })
    writeFileSync(dest, Buffer.from(bytes, 'base64'))
  }
  const errors: string[] = []
  page.on('pageerror', (e) => errors.push(e.message))
  await page.setViewportSize({ width: 2400, height: 1300 })
  await project.open(page)
  const row = (panel: string, name: string) => project.row(page, panel, name)
  const view = project.panel(page, 'viewport')
  const tools = page.locator('[data-panel^="gparam/tools"]')
  const quick = (name: string) => view.getByRole('button', { name, exact: true })
  const values = project.panel(page, 'values').getByRole('option')
  const loaded = 'Showing m11_00_00_00: 5 parts.'
  await row('files', 'm11_00_0000').click()
  await row('groups', 'Sea Waves').click()
  await row('fields', 'depth').click()
  await expect(values).toHaveCount(3)
  await expect(quick("Load GPARAM's Map")).toBeEnabled({ timeout: 120_000 })
  await quick("Load GPARAM's Map").click()
  await expect(quick('Frame Map')).toBeEnabled({ timeout: 120_000 })
  await quick('Frame Map').click()
  await quick('Viewport Preview').click()
  await expect(tools.getByText(loaded)).toBeVisible()
  const follow = tools.getByRole('checkbox', { name: "Follow the selected value's time" })
  await follow.click()
  await expect(follow).toBeChecked()
  await values.nth(1).getByText('Row 1', { exact: true }).click()
  const hours = values.nth(1).getByRole('textbox').nth(1)
  await expect(tools.getByText('Lit at 6.50.')).toBeVisible()
  await hours.fill('8.75')
  await hours.press('Enter')
  await expect(tools.getByText('Lit at 8.75.')).toBeVisible()
  await expect(row('files', 'm11_00_0000*')).toBeVisible()
  await project.picture(page, 'lighting')

  await quick('Unload Map').click()
  await expect(tools.getByText('No map is shown.')).toBeVisible()
  const picker = tools.getByRole('region', { name: 'Map', exact: true })
  const search = picker.getByRole('textbox')
  await search.fill('m10')
  const map = picker.getByRole('button', { name: /m11_00_00_00/ })
  await expect(map).toHaveCount(0)
  await search.fill('m11+00')
  await map.click()
  await tools.getByRole('button', { name: 'Load Picked Map' }).click()
  await expect(tools.getByText(loaded)).toBeVisible({ timeout: 120_000 })
  await expect(tools.getByText('Lit at 8.75.')).toBeVisible()
  await project.picture(page, 'pick')
  expect(errors).toEqual([])
})
