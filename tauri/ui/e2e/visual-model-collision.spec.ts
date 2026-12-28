import { existsSync } from 'node:fs'
import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

const project = editorProject({
  name: 'visual-model-collision',
  editor: 'model',
  files: '../../crates/ed-model/tests/fixtures/ui_asset',
  game: 8,
  enables: { EnableModelEditor: true },
})

test('build both asset collision layers and remap their material together', async ({ page }) => {
  test.setTimeout(450_000)
  const errors: string[] = []
  page.on('pageerror', (error) => errors.push(error.message))
  await page.setViewportSize({ width: 1840, height: 1260 })
  await project.open(page)
  await project.panel(page, 'files').getByRole('tab', { name: 'Assets', exact: true }).click()
  const row = project.row(page, 'files', 'aeg001_003')
  await row.click()
  await expect(project.panel(page, 'viewport').locator('canvas')).toBeVisible({ timeout: 120_000 })
  const tools = page.locator('[data-panel^="model/tools"]')
  const button = (name: string | RegExp) => tools.getByRole('button', { name, exact: true })
  const tab = (name: string) => tools.getByRole('tab', { name, exact: true })
  const picker = tools.getByRole('combobox', { name: 'The tool to show' })
  if (await picker.count()) {
    await picker.click()
    await page.getByRole('option', { name: 'Collision', exact: true }).click()
  } else await button('Collision').click()
  await expect(tab('Edit')).toBeVisible({ timeout: 45_000 })
  await tab('Material').click()
  await project.picture(page, '1-materials')
  await tab('Create').click()
  const build = button('Build Collision')
  await expect(build).toBeEnabled({ timeout: 45_000 })
  await button('None').click()
  await expect(build).toBeDisabled()
  await button('All').click()
  await expect(build).toBeEnabled()
  await project.picture(page, '2-layers')
  await build.click()
  await expect(tools.getByText(/^Built 2 triangles into/)).toBeVisible({ timeout: 90_000 })
  await expect(row).toContainText('*')
  await tab('Replace Materials').click()
  const material = button(/2 high, 2 low/)
  await material.click()
  await button('Replace (4 faces)').click()
  await expect(tools.getByRole('status').filter({ hasText: /^Replaced .+ on 4 faces\./ })).toBeVisible({
    timeout: 45_000,
  })
  await project.picture(page, '3-remapped')
  await page.keyboard.press('Control+z')
  await expect(button(/2 high, 2 low/)).toBeVisible()
  await page.keyboard.press('Control+s')
  await expect
    .poll(() => existsSync(project.path('asset/aeg/aeg001/aeg001_003_h.geomhkxbnd.dcx')), { timeout: 60_000 })
    .toBe(true)
  await expect(row).not.toContainText('*')
  expect(errors).toEqual([])
})
