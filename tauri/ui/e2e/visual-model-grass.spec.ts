import { existsSync } from 'node:fs'
import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

const project = editorProject({
  name: 'visual-model-grass',
  editor: 'model',
  files: '../../crates/ed-model/tests/fixtures/ui_asset',
  game: 8,
  enables: { EnableModelEditor: true },
})

test('create and rebuild an asset GRASS file on selected model meshes', async ({ page }) => {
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
  const picker = tools.getByRole('combobox', { name: 'The tool to show' })
  if (await picker.count()) {
    await picker.click()
    await page.getByRole('option', { name: 'Grass', exact: true }).click()
  } else await button('Grass').click()
  const build = button('Build GRASS File')
  await expect(build).toBeEnabled({ timeout: 60_000 })
  await button('Choose None').click()
  await expect(build).toBeDisabled()
  await button('Choose All').click()
  await expect(build).toBeEnabled()
  await project.picture(page, '1-meshes')
  await build.click()
  await expect(tools.getByRole('status')).toContainText('Built GRASS file', { timeout: 45_000 })
  await expect(row).toContainText('*')
  await expect(button('Rebuild GRASS File')).toBeEnabled()
  await page.keyboard.press('Control+z')
  await expect(build).toBeEnabled()
  await build.click()
  const rebuild = button('Rebuild GRASS File')
  await expect(rebuild).toBeEnabled()
  await page.keyboard.press('Control+s')
  await expect
    .poll(() => existsSync(project.path('asset/aeg/aeg001/aeg001_003.geombnd.dcx')), { timeout: 60_000 })
    .toBe(true)
  await expect(row).not.toContainText('*')
  await tools.getByRole('checkbox').first().click()
  await rebuild.click()
  await expect(row).toContainText('*')
  await project.picture(page, '2-rebuilt')
  expect(errors).toEqual([])
})
