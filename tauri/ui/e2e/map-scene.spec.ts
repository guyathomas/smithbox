import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

// A map in 3D. The maps are made by crates/ed-map/tests/page.rs, and have no files of models: markers are in their place. What a
// picture shows is tested from Rust (crates/ed-map/src/scene/tests.rs)
const project = editorProject({
  name: 'map-scene',
  editor: 'map',
  files: '../../crates/ed-map/tests/fixtures/page_project',
  game: 8,
  enables: { EnableMapEditor: true },
})

test('a map in its viewports', async ({ page }) => {
  test.setTimeout(600_000)
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await page.setViewportSize({ width: 1720, height: 1000 })
  await project.open(page)
  const viewport = project.panel(page, 'viewport')
  const contents = project.panel(page, 'contents')
  const button = (name: string) => viewport.getByRole('button', { name, exact: true })
  const tree = (name: RegExp) => contents.getByRole('treeitem', { name })
  const menuItem = (name: RegExp) => page.locator('.kit-popup').getByRole('menuitem', { name })
  await expect(button('Characters')).toBeVisible({ timeout: 120_000 })

  await project
    .panel(page, 'maps')
    .getByRole('option', { name: /m10_00_00_00/ })
    .click({ button: 'right' })
  await menuItem(/^Load Map( |$)/).click()
  await expect(tree(/^\s*Part/)).toBeVisible({ timeout: 30_000 })
  await tree(/^\s*Part/).dblclick()
  await tree(/^\s*Enemy/).dblclick()

  // Framed, it is in the middle, where a click finds it
  const enemy = tree(/^\s*c1000_9000/)
  await enemy.dblclick()
  await expect(enemy).toHaveAttribute('aria-selected', 'true')
  const canvas = viewport.locator('canvas').first()
  const clickInMiddle = async () => {
    const box = (await canvas.boundingBox())!
    await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2)
    await page.waitForTimeout(300)
    return enemy.getAttribute('aria-selected')
  }
  await tree(/^\s*c0000_9000/).click()
  await expect(enemy).toHaveAttribute('aria-selected', 'false')
  await expect.poll(clickInMiddle, { timeout: 60_000 }).toBe('true')
  await project.picture(page, '1-framed')

  // Three more, each with its own camera
  await page.getByRole('menuitem', { name: 'View', exact: true }).click()
  await menuItem(/^Add Top, Front and Right Viewports/).click()
  await expect(viewport.locator('canvas')).toHaveCount(4, { timeout: 60_000 })
  await page.waitForTimeout(3000)
  await project.picture(page, '2-axes')

  await button('Characters').first().click()
  await expect(button('Characters').first()).toHaveAttribute('aria-pressed', 'false')

  // The regions of a type
  const openTypes = async () => {
    await button('Settings').first().click()
    await menuItem(/^Region Types/).hover()
  }
  await openTypes()
  const type = page.locator('.kit-popup').getByRole('menuitemcheckbox').last()
  await expect(type).toBeVisible()
  await project.picture(page, '3-regions')
  await page.keyboard.press('Escape')
  await page.keyboard.press('Escape')
  await page.keyboard.press('Escape')

  // The tool for the look of the active viewport
  const tools = page.locator('[data-panel^="map/tools"]')
  await tools.getByRole('button', { name: 'Viewport Rendering', exact: true }).click()
  await tools.getByText('Shadows', { exact: true }).click()
  const shadows = tools.getByRole('checkbox', { name: 'Sun Shadows', exact: true })
  await expect(shadows).toBeVisible()
  await tools.getByText('Map Lighting', { exact: true }).click()
  await expect(tools.getByRole('combobox', { name: /^GPARAM: / })).toBeVisible()
  await project.picture(page, '4-rendering')
  expect(problems).toEqual([])
})
