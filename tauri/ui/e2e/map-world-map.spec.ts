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
  await page.getByRole('menuitem', { name: 'View', exact: true }).click()
  await page.getByRole('menuitemcheckbox', { name: /^Map Information/ }).click()
  const panel = page.locator('[data-panel^="map/world-map"]')
  const canvas = panel.getByRole('application')
  await expect(canvas).toBeVisible()
  await expect(panel.getByText("Reading the game's map tiles...")).toHaveCount(0, { timeout: 20_000 })

  // The maps under the middle of the image
  const middle = async () => {
    const box = (await canvas.boundingBox())!
    return [box.x + box.width / 2, box.y + box.height / 2] as const
  }
  const [x, y] = await middle()
  await page.mouse.move(x, y)
  await expect(panel.getByRole('tooltip')).toContainText('m60_')
  await page.mouse.click(x, y, { button: 'right' })
  await expect(panel.getByRole('button', { name: /^Load m60_/ }).first()).toBeVisible()
  await project.picture(page, '1-maps')

  // Nearer, around the pointer
  for (let i = 0; i < 12; i++) await page.mouse.wheel(0, -100)
  await project.picture(page, '2-near')
  await page.keyboard.press('Home')

  await panel.getByRole('button', { name: 'Mode and map source' }).click()
  const popup = page.locator('.kit-popup')
  await popup.getByRole('menuitem', { name: 'Mode', exact: true }).hover()
  await popup.getByRole('menuitemcheckbox', { name: 'Map Information Editor' }).click()
  await expect(panel.getByText('4 tiles in m60.')).toBeVisible({ timeout: 20_000 })
  await panel.getByRole('option', { name: '1 Clear' }).click()

  // The tiles are at the left edge of the image, which begins off the page
  const [left, top] = await middle()
  await page.mouse.move(left, top)
  for (let i = 0; i < 14; i++) await page.mouse.wheel(0, 100)
  await page.mouse.down({ button: 'middle' })
  await page.mouse.move(left + 130, top, { steps: 4 })
  await page.mouse.up({ button: 'middle' })
  await project.picture(page, '3-out')
  const canvasBox = (await canvas.boundingBox())!
  const labels = panel.getByRole('tooltip')
  let place: [number, number] | undefined
  for (let down = 15; down < canvasBox.height && !place; down += 20) {
    for (let across = 15; across < canvasBox.width && !place; across += 20) {
      await page.mouse.move(canvasBox.x + across, canvasBox.y + down)
      if (!(await labels.count())) continue
      if (/m60_08_10_02, pixel/.test((await labels.textContent({ timeout: 1000 }).catch(() => '')) ?? ''))
        place = [canvasBox.x + across, canvasBox.y + down]
    }
  }
  expect(place).toBeDefined()
  await page.mouse.move(...place!)
  await page.mouse.down()
  await page.mouse.move(place![0] + 8, place![1] + 5, { steps: 4 })
  await page.mouse.up()
  await expect(panel.getByText('tiles have unsaved changes.')).toBeVisible()
  await expect(labels).toContainText('Weather: 1 Clear')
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
