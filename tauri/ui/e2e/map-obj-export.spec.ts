import { mkdirSync, readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

// A map with an asset that has a model and textures, made by crates/ed-maptools/tests/obj_export.rs
const project = editorProject({
  name: 'map-obj-export',
  editor: 'map',
  files: '../../crates/ed-maptools/tests/fixtures/obj_export_project',
  game: 8,
  enables: { EnableMapEditor: true },
})

test('a map is written as an OBJ with its textures', async ({ page }) => {
  test.setTimeout(90_000)
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await page.setViewportSize({ width: 1720, height: 1300 })
  await project.open(page)
  const maps = project.panel(page, 'maps')
  const tools = page.locator('[data-panel^="map/tools"]')
  const button = (name: string) => tools.getByRole('button', { name, exact: true })

  await maps.getByRole('textbox').fill('m10_00_00_00')
  await maps.getByRole('option', { name: /m10_00_00_00/ }).click({ button: 'right' })
  await page
    .locator('.kit-popup')
    .getByRole('menuitem', { name: /^Load Map( |$)/ })
    .click()
  await expect(project.panel(page, 'contents').getByRole('treeitem', { name: /^\s*Part/ })).toBeVisible({
    timeout: 30_000,
  })

  const picker = tools.getByRole('combobox', { name: 'The tool to show' })
  if (await picker.count()) await picker.click()
  await page.getByText('Map Extraction', { exact: true }).click()
  // The map that was loaded is the selection
  await expect(tools.getByText('1 selected.')).toBeVisible()
  const folder = join(project.folder(), 'out')
  mkdirSync(folder)
  const data = { name: 'test/answer-dialogs', project: null, args: [{ kind: 'Paths', paths: [folder] }] }
  expect((await page.request.post(new URL('/api/call', page.url()).href, { data })).ok()).toBe(true)
  await button('Set Output Directory').click()
  await expect(tools.getByRole('textbox', { name: 'Output Directory' })).toHaveValue(folder)
  await tools.getByRole('textbox', { name: 'File Name' }).fill('castle')
  await button('Export Selection').click()
  const confirm = page.getByRole('dialog')
  await expect(confirm).toContainText(join(folder, 'castle.obj'))
  await confirm.getByRole('button', { name: 'Create new files' }).click()
  await expect(tools.getByRole('status')).toContainText('Exported 1 objects and 2 textures')
  await expect(tools.getByText(/ground: it doesn't draw/)).toBeVisible()
  await project.picture(page, '1-exported')
  expect(readdirSync(folder).sort()).toEqual(['Textures', 'castle.mtl', 'castle.obj'])
  expect(readdirSync(join(folder, 'Textures')).sort()).toEqual(['aet010_001_a.png', 'aet020_005_n.png'])
  expect(readFileSync(join(folder, 'castle.mtl'), 'utf8')).toContain('map_Kd Textures/aet010_001_a.png')
  const obj = join(folder, 'castle.obj')
  const saved = readFileSync(obj)
  await button('Export Selection').click()
  await confirm.getByRole('button', { name: 'Create new files' }).click()
  await expect(tools.getByText(/already exists/)).toBeVisible()
  expect(readFileSync(obj)).toEqual(saved)
  await button('Export Selection').click()
  await confirm.getByRole('button', { name: 'Replace existing files' }).click()
  await expect(tools.getByRole('status')).toContainText('Exported 1 objects and 2 textures')
  expect(readFileSync(obj)).toEqual(saved)
  expect(problems).toEqual([])
})
