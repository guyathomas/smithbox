import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

const project = editorProject({
  name: 'map-variant',
  editor: 'map',
  files: '../../crates/ed-map/tests/fixtures/page_project',
  game: 8,
  enables: { EnableMapEditor: true },
})

test('make a variant from a map part and switch between its copies', async ({ page }) => {
  test.setTimeout(150_000)
  await page.setViewportSize({ width: 1850, height: 1250 })
  const errors: string[] = []
  page.on('pageerror', (e) => errors.push(e.message))
  mkdirSync(project.path('asset/aeg/aeg001'), { recursive: true })
  const original = project.path('asset/aeg/aeg001/aeg001_001.geombnd.dcx')
  const source = readFileSync(join(import.meta.dirname, '../../crates/ed-maptools/tests/fixtures/variant/aeg.map'))
  writeFileSync(original, source)
  await project.open(page)
  const maps = project.panel(page, 'maps')
  const tree = (name: RegExp) => project.panel(page, 'contents').getByRole('treeitem', { name })
  await maps.getByRole('textbox').fill('m10_00')
  await maps.getByRole('option', { name: /m10_00_00_00/ }).click({ button: 'right' })
  await page.getByRole('menuitem', { name: /^Load Map( |$)/ }).click()
  await expect(tree(/^\s*m10_00_00_00/)).toBeVisible({ timeout: 30_000 })
  await tree(/^\s*Part/).dblclick()
  await tree(/^\s*Asset/).dblclick()
  const part = tree(/^\s*AEG001_001_9000/)
  await part.click()
  const tools = page.locator('[data-panel^="map/tools"]')
  const picker = tools.getByRole('combobox', { name: 'The tool to show' })
  if (await picker.count()) await picker.click()
  await page.getByText('Variant', { exact: true }).last().click()
  const before = tools.getByText(/1 selected parts use AEG001_001/i)
  const after = tools.getByText(/1 selected parts use AEG999_045/i)
  await expect(before).toBeVisible()
  await part.click({ button: 'right' })
  await page.getByRole('menuitem', { name: /^Make Variant/ }).click()
  const dialog = page.getByRole('dialog', { name: 'Make Variant' })
  const name = dialog.getByRole('textbox', { name: 'New Name' })
  await expect(name).toHaveValue(/^aeg\d{3}_\d{3}$/i)
  await name.fill('AEG999_045')
  await name.press('Enter')
  await expect(dialog.getByText(/aeg999_045.geombnd.dcx/i)).toBeVisible({ timeout: 30_000 })
  await dialog.getByRole('checkbox', { name: /Switch the 1 Selected Parts/ }).check()
  await project.picture(page, '1-copy')
  await dialog.getByRole('button', { name: 'Make Variant', exact: true }).click()
  await expect(dialog).toHaveCount(0, { timeout: 30_000 })
  await expect(after).toBeVisible({ timeout: 15_000 })
  await expect(tools.getByText(/Made AEG999_045 from AEG001_001/)).toBeVisible()
  await project.picture(page, '2-copied')
  await tools.getByRole('button', { name: 'AEG001_001 (original)' }).click()
  await expect(before).toBeVisible()
  await page.keyboard.press('Control+z')
  await expect(after).toBeVisible()
  await page.keyboard.press('Control+z')
  await expect(before).toBeVisible()
  expect(readFileSync(original)).toEqual(source)
  expect(readFileSync(project.path('asset/aeg/aeg999/aeg999_045.geombnd.dcx')).length).toBeGreaterThan(0)
  expect(errors).toEqual([])
})
