import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

const project = editorProject({
  name: 'map-prefab',
  editor: 'map',
  files: '../../crates/ed-map/tests/fixtures/page_project',
  game: 8,
  enables: { EnableMapEditor: true },
})

test('save, filter and re-import a prefab with independent history', async ({ page }) => {
  test.setTimeout(300_000)
  const errors: string[] = []
  page.on('pageerror', (error) => errors.push(error.message))
  await page.setViewportSize({ width: 1800, height: 1180 })
  await project.open(page)
  const maps = project.panel(page, 'maps')
  const tree = (name: RegExp) => project.panel(page, 'contents').getByRole('treeitem', { name })
  const tools = page.locator('[data-panel^="map/tools"]')
  const scene = project.panel(page, 'viewport')
  const tool = async (name: string) => {
    const picker = tools.getByRole('combobox', { name: 'The tool to show' })
    if (await picker.count()) await picker.click()
    await page.getByText(name, { exact: true }).last().click()
  }
  const button = (name: string) => tools.getByRole('button', { name, exact: true })

  await maps.getByRole('textbox').fill('m10_00')
  await maps.getByRole('option', { name: /m10_00_00_00/ }).click({ button: 'right' })
  await page.getByRole('menuitem', { name: /^Load Map( |$)/ }).click()
  await expect(tree(/^\s*m10_00_00_00/)).toBeVisible({ timeout: 30_000 })
  await expect(scene.locator('canvas')).toBeVisible({ timeout: 120_000 })
  await tree(/^\s*Part/).dblclick()
  await tree(/^\s*Enemy/).dblclick()
  await tree(/^\s*c1000_9000/).click()
  await tool('Prefabs')
  await expect(tools).toContainText('1 object selected for export')
  for (const [name, text] of [
    ['Prefab name', 'Outpost'],
    ['Comma-separated tags', 'field, guard'],
  ] as const) {
    const input = tools.getByRole('textbox', { name })
    await input.fill(text)
    await input.press('Enter')
  }
  await button('Create prefab').click()
  await expect(tools.getByRole('status')).toContainText('Saved 1 object to Outpost.json')
  const search = tools.getByRole('searchbox')
  await search.fill('another')
  await expect(tools).toContainText('No matching prefabs')
  await search.fill('GUARD out')
  await expect(tools.getByRole('option', { name: /Outpost.*field.*guard/ })).toHaveCount(1)
  const atOrb = tools.getByRole('checkbox', { name: 'Place at placement orb' })
  if (await atOrb.isChecked()) await atOrb.click()
  const added = tree(/Outpost.*c1000/)
  await button('Import prefab').click()
  await expect(added).toHaveCount(1)
  await expect(tools.getByRole('status')).toContainText('Added 1 object to m10_00_00_00')
  await button('Import prefab').click()
  await expect(added).toHaveCount(2)
  await expect(tools.getByRole('status')).toContainText('Renamed 1')
  await project.picture(page, '1-repeated')
  await page.keyboard.press('Control+z')
  await expect(added).toHaveCount(1)
  await page.keyboard.press('Control+z')
  await expect(added).toHaveCount(0)
  await expect(button('Import prefab')).toBeEnabled()
  expect(errors).toEqual([])
})
