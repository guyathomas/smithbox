import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

const project = editorProject({
  name: 'map-scene',
  editor: 'map',
  files: '../../crates/ed-map/tests/fixtures/page_project',
  game: 8,
  enables: { EnableMapEditor: true },
})

test('frame a loaded map, select a part and change the viewport filters', async ({ page }) => {
  test.setTimeout(300_000)
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await page.setViewportSize({ width: 1720, height: 1000 })
  await project.open(page)
  const maps = project.panel(page, 'maps')
  const contents = project.panel(page, 'contents')
  const scene = project.panel(page, 'viewport')
  const tree = (name: RegExp) => contents.getByRole('treeitem', { name })
  const menu = async (name: string) => {
    await scene.getByRole('button', { name: 'Settings', exact: true }).click()
    await page.getByRole('menuitem', { name, exact: true }).hover()
  }

  await maps.getByRole('textbox').fill('m10_00')
  await maps.getByRole('option', { name: /m10_00_00_00/ }).click({ button: 'right' })
  await page.getByRole('menuitem', { name: /^Load Map( |$)/ }).click()
  await expect(tree(/^\s*m10_00_00_00/)).toBeVisible({ timeout: 30_000 })
  await expect(scene.locator('canvas')).toBeVisible({ timeout: 120_000 })
  await expect(scene).toContainText('6 of 6 objects visible', { timeout: 30_000 })
  await tree(/^\s*Part/).dblclick()
  await tree(/^\s*Collision/).dblclick()
  await tree(/^\s*h000100/).click()
  await scene.getByRole('button', { name: 'Frame selection', exact: true }).click()
  await expect(scene.getByText('h000100', { exact: true })).toBeVisible({ timeout: 60_000 })
  await project.picture(page, '1-selection')
  await menu('Object filters')
  await page.getByRole('menuitemcheckbox', { name: 'Characters', exact: true }).click()
  await expect(scene).toContainText('4 of 6 objects visible')
  await page.keyboard.press('Escape')
  await page.keyboard.press('Escape')
  await menu('Region types')
  await page.getByRole('menuitemcheckbox', { name: /Other \(1\)/ }).click()
  await expect(scene).toContainText('3 of 6 objects visible')
  await page.keyboard.press('Escape')
  await page.keyboard.press('Escape')
  await project.picture(page, '2-filters')
  const tools = page.locator('[data-panel^="map/tools"]')
  const picker = tools.getByRole('combobox', { name: 'The tool to show' })
  const button = (name: string) => tools.getByRole('button', { name, exact: true })
  const choose = async (name: string) => {
    if (await picker.count()) {
      await picker.click()
      await page.getByRole('option', { name: new RegExp(`${name}$`) }).click()
    } else {
      await button(name).click()
    }
  }
  await choose('Record Camera')
  const mode = tools.getByRole('checkbox', { name: 'Record Mode', exact: true })
  await mode.click()
  await expect(scene.getByText(/^Record Mode: press /)).toBeVisible()
  await button('Record').click()
  await expect(scene.getByRole('status').filter({ hasText: /Recording .* to stop/ })).toBeVisible({ timeout: 30_000 })
  await scene.getByRole('button', { name: 'Frame all', exact: true }).click()
  await expect(tools.getByText(/^Recording: .* (?:[2-9]|\d{2,}) samples\./)).toBeVisible({ timeout: 30_000 })
  await project.picture(page, '3-camera')
  await mode.click()
  await expect(tools.getByText(/^Saved clip /)).toBeVisible({ timeout: 30_000 })
  const clip = tools.getByRole('textbox', { name: 'Rename', exact: true }).first()
  await clip.fill('Camera Path')
  await clip.press('Enter')
  await expect(clip).toHaveValue('Camera Path')
  await button('Play').first().click()
  await expect(tools.getByText(/^Playing Camera Path/)).toBeVisible()
  await button('Stop Playback').click()
  await button('Delete').first().click()
  await button('Confirm').click()
  await expect(clip).toHaveCount(0)
  await choose('Viewport Rendering')
  await tools.getByText('Shadows', { exact: true }).click()
  await expect(tools.getByRole('checkbox', { name: 'Sun Shadows', exact: true })).toBeVisible()
  await tools.getByText('Map Lighting', { exact: true }).click()
  await expect(tools.getByRole('combobox', { name: /^GPARAM: / })).toBeVisible()
  await project.picture(page, '4-rendering')
  expect(problems).toEqual([])
})
