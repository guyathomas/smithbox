import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

const project = editorProject({
  name: 'map-world',
  editor: 'map',
  files: '../../crates/ed-map/tests/fixtures/page_project',
  game: 8,
  enables: { EnableMapEditor: true },
})

test('An information tile paints without the menu image, has independent undo and saves through the map editor', async ({
  page,
}) => {
  test.setTimeout(190_000)
  await page.setViewportSize({ width: 1850, height: 1250 })
  const errors: string[] = []
  page.on('pageerror', (error) => errors.push(error.message))
  const before = readFileSync(join(import.meta.dirname, '../../crates/ed-maptools/tests/fixtures/world/tile.before'))
  const folder = project.path('map/m60/m60_08_10_02')
  mkdirSync(folder, { recursive: true })
  const file = join(folder, 'm60_08_10_02.mapinfotexbnd.dcx')
  writeFileSync(file, before)
  await project.open(page)
  await expect(project.panel(page, 'maps').getByRole('textbox')).toBeVisible({ timeout: 30000 })
  await page.getByRole('menuitem', { name: 'View', exact: true }).click()
  await page.getByRole('menuitemcheckbox', { name: 'Map Information' }).click()
  const world = project.panel(page, 'world')
  const button = (name: string) => world.getByRole('button', { name, exact: true })
  await button('Map Information Editor').click()
  await button('Zoom to tile').click()
  const canvas = world.locator('canvas')
  await expect(canvas).toBeVisible()
  await expect(button('Undo')).toBeDisabled()
  await canvas.click()
  await expect(button('Save all (1)')).toBeEnabled()
  await expect(button('Undo')).toBeEnabled()
  await button('Undo').click()
  await expect(button('Save all (0)')).toBeDisabled()
  await button('Redo').click()
  await expect(button('Save all (1)')).toBeEnabled()
  expect(readFileSync(file).equals(before)).toBe(true)
  await project.picture(page, '1-brush')
  await button('Save all (1)').click()
  await expect.poll(() => readFileSync(file).equals(before)).toBe(false)
  await expect(button('Save all (0)')).toBeDisabled()
  await button('Undo').click()
  await expect(button('Save all (1)')).toBeEnabled()
  await button('Reload').click()
  await page.getByRole('dialog').getByRole('button', { name: 'Reload', exact: true }).click()
  await expect(button('Undo')).toBeDisabled()
  await expect(button('Redo')).toBeDisabled()
  await expect(button('Save all (0)')).toBeDisabled()
  expect(errors).toEqual([])
})
