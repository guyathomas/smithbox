import { existsSync, readdirSync } from 'node:fs'
import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

// Two maps of Dark Souls III with map pieces, objects and their textures, made by crates/ed-maptools/tests/asset_transfer.rs
const project = editorProject({
  name: 'map-asset-transfer',
  editor: 'map',
  files: '../../crates/ed-maptools/tests/fixtures/asset_transfer_project',
  game: 5,
  enables: { EnableMapEditor: true, EnableTextureViewer: true },
})

test('parts come from another map with their models, and textures from other binders', async ({ page }) => {
  test.setTimeout(120_000)
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await page.setViewportSize({ width: 1720, height: 1400 })
  await project.open(page)
  const maps = project.panel(page, 'maps')
  const tools = page.locator('[data-panel^="map/tools"]')
  const button = (name: string) => tools.getByRole('button', { name, exact: true })
  const part = (name: RegExp) => project.panel(page, 'contents').getByRole('treeitem', { name })

  for (const map of ['m31_00_00_00', 'm30_00_00_00']) {
    await maps.getByRole('textbox').fill(map)
    await maps.getByRole('option', { name: new RegExp(map) }).click({ button: 'right' })
    await page
      .locator('.kit-popup')
      .getByRole('menuitem', { name: /^Load Map( |$)/ })
      .click()
    await expect(maps.getByRole('option', { name: new RegExp(map) })).toHaveAttribute('aria-selected', 'true')
    await expect(part(/^\s*Part( |$)/)).toBeVisible({ timeout: 30_000 })
  }

  await button('Transfer').click()
  await tools.getByRole('combobox', { name: /^Source Map/ }).click()
  await page
    .locator('.kit-popup')
    .getByRole('option', { name: /m31_00_00_00/ })
    .click()
  await expect(tools.getByText('3 map pieces and 2 objects in m31_00_00_00.')).toBeVisible()
  await tools.getByRole('checkbox', { name: 'wall_a' }).click()
  await expect(tools.getByText('Checked: 1 map pieces, 0 objects')).toBeVisible()
  await button('Check Shown').click()
  await project.picture(page, '1-parts')
  await button('Transfer 5 Parts').click()
  const dialog = page.getByRole('dialog')
  await expect(dialog.getByText('Copy 4 parts from m31_00_00_00 into m30_00_00_00?')).toBeVisible()
  await expect(dialog.getByText(/^Uses 4 textures: 0 already in the target binders/)).toBeVisible({ timeout: 30_000 })
  await project.picture(page, '2-confirm')
  await dialog.getByRole('button', { name: 'Transfer', exact: true }).click()
  await expect(tools.getByRole('status')).toContainText('Copied 4 parts into m30_00_00_00, with 1 ported', {
    timeout: 30_000,
  })
  await expect(tools.getByRole('status')).toContainText('Copied 2 textures and 1 low detail twins')
  expect(readdirSync(project.path('map/m30_00_00_00')).length).toBe(3)

  await tools.getByRole('tab', { name: 'Textures' }).click()
  await button('Scan').click()
  await expect(tools.getByText('2 of 2 checked.')).toBeVisible({ timeout: 30_000 })
  await expect(tools.getByText('m_shared_a')).toBeVisible()
  await project.picture(page, '3-missing')
  await button('Add Checked (2)').click()
  await dialog.getByRole('button', { name: 'Add', exact: true }).click()
  await expect(tools.getByText('Every map texture the parts use is in this map')).toBeVisible({ timeout: 30_000 })
  await expect(tools.getByRole('status')).toContainText('Added 2 textures and 1 low detail versions')
  await project.picture(page, '4-added')
  expect(existsSync(project.path('map/m30/m30_0000.tpfbhd'))).toBe(true)
  expect(problems).toEqual([])
})
