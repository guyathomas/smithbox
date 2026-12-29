import { readFileSync } from 'node:fs'
import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

// Images of the world map and map information, made by crates/ed-maptools/tests/world_map.rs
const project = editorProject({
  name: 'map-world-map',
  editor: 'map',
  files: '../../crates/ed-maptools/tests/fixtures/world_map_project',
  game: 8,
  enables: { EnableMapEditor: true, EnableParamEditor: true },
})

test('the world map picks maps, and its map information is painted and saved', async ({ page }) => {
  test.setTimeout(90_000)
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await page.setViewportSize({ width: 1720, height: 1100 })
  await project.open(page)
  await expect(project.panel(page, 'maps').getByRole('textbox')).toBeVisible({ timeout: 30_000 })
  await page.getByRole('menuitem', { name: 'View', exact: true }).click()
  await page.getByRole('menuitemcheckbox', { name: /^Map Information/ }).click()
  const panel = project.panel(page, 'world')
  const canvas = panel.locator('canvas')
  await expect(canvas).toBeVisible()
  await expect(panel.getByText('The map images are unavailable.', { exact: false })).toHaveCount(0)

  // The maps under the middle of the image
  const middle = async () => {
    const box = (await canvas.boundingBox())!
    return [box.x + box.width / 2, box.y + box.height / 2] as const
  }
  const [x, y] = await middle()
  await page.mouse.move(x, y)
  await expect(panel.getByRole('tooltip')).toContainText('m60_')
  await page.mouse.click(x, y, { button: 'right' })
  await expect(panel.getByRole('button', { name: 'Load', exact: true }).first()).toBeVisible()
  await project.picture(page, '1-maps')

  // Nearer, around the pointer
  for (let i = 0; i < 12; i++) await page.mouse.wheel(0, -100)
  await project.picture(page, '2-near')
  await page.keyboard.press('Home')

  await panel.getByRole('button', { name: 'Map Information Editor' }).click()
  await expect(panel.getByText('4 tiles in m60.')).toBeVisible({ timeout: 20_000 })
  await panel.getByRole('button', { name: '1 Clear' }).click()
  await panel.getByRole('button', { name: 'Zoom to tile' }).click()
  await project.picture(page, '3-near')
  const labels = panel.getByRole('tooltip')
  const place = await middle()
  await page.mouse.move(...place)
  await expect(labels).toContainText('m60_08_10_02')
  await page.mouse.down()
  await page.mouse.move(place[0] + 8, place[1] + 5, { steps: 4 })
  await page.mouse.up()
  await expect(panel.getByText('tiles have unsaved changes.')).toBeVisible()
  await expect(labels).toContainText('Weather 1 Clear')
  await project.picture(page, '4-painted')

  await page.keyboard.press('Control+z')
  await expect(panel.getByText('tiles have unsaved changes.')).toHaveCount(0)
  await page.keyboard.press('Control+y')
  await expect(panel.getByText('tiles have unsaved changes.')).toBeVisible()
  const file = project.path('other/mapinfotex/m60_08_10_02.mapinfotexbnd.dcx')
  const before = readFileSync(file)
  await page.keyboard.press('Control+s')
  await expect(panel.getByText('tiles have unsaved changes.')).toHaveCount(0)
  expect(readFileSync(file).equals(before)).toBe(false)
  expect(problems).toEqual([])
})
