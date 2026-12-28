import { readFileSync, writeFileSync } from 'node:fs'
import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

// The maps are made by crates/ed-map/tests/page.rs
test.describe('Map Editor', () => {
  const project = editorProject({
    name: 'map-ui',
    editor: 'map',
    files: '../../crates/ed-map/tests/fixtures/page_project',
    game: 8,
    enables: { EnableMapEditor: true },
  })

  test('a map is loaded, edited, checked and saved', async ({ page }) => {
    test.setTimeout(180_000)
    const problems: string[] = []
    page.on('pageerror', (error) => problems.push(error.message))
    await page.setViewportSize({ width: 1720, height: 1300 })
    const maps = project.panel(page, 'maps')
    const contents = project.panel(page, 'contents')
    const tree = (name: RegExp) => contents.getByRole('treeitem', { name })
    const menu = (name: RegExp) => page.getByRole('menuitem', { name })

    const openCollisions = async () => {
      await project.open(page)
      await maps.getByRole('textbox').fill('m10_00')
      await maps.getByRole('option', { name: /m10_00_00_00/ }).click({ button: 'right' })
      await menu(/^Load Map( |$)/).click()
      await expect(tree(/^\s*m10_00_00_00/)).toBeVisible({ timeout: 30_000 })
      await tree(/^\s*Part/).dblclick()
      await tree(/^\s*Collision/).dblclick()
    }
    await openCollisions()
    await tree(/^\s*h000100/).click()
    await expect(
      project.panel(page, 'properties').getByRole('textbox', { name: 'Model Name', exact: true }),
    ).toHaveValue('h000100', { timeout: 30_000 })
    await project.picture(page, '1-loaded')

    // An enemy stands on it
    await page.keyboard.press('Delete')
    await expect(page.getByRole('dialog')).toContainText('h000100', { timeout: 15_000 })
    await project.picture(page, '2-references')
    await page.getByRole('button', { name: 'No', exact: true }).click()
    await expect(tree(/^\s*h000100/)).toHaveCount(0)

    // The check finds what it left
    await page.keyboard.press('ControlOrMeta+s')
    const check = page.locator('.window').filter({ hasText: 'c1000_9000' })
    await expect(check).toBeVisible()
    await project.picture(page, '3-check')
    await check.getByRole('button', { name: 'Close' }).last().click()

    // Steps
    const tools = page.locator('[data-panel^="map/tools"]')
    const picker = tools.getByRole('combobox', { name: 'The tool to show' })
    if (await picker.count()) await picker.click()
    await page.getByText('Edit History', { exact: true }).last().click()
    await expect(tools.getByText(/1\. /)).toBeVisible()
    await project.picture(page, '4-history')
    await page.keyboard.press('ControlOrMeta+z')
    await expect(tree(/^\s*h000100/)).toBeVisible()

    // A copy, and its menu
    await tree(/^\s*h000100/).click({ button: 'right' })
    await project.picture(page, '5-menu')
    await menu(/^Duplicate Ctrl/).click()
    await expect(tree(/^\s*h000100_/)).toBeVisible({ timeout: 30000 })
    await expect(project.panel(page, 'properties').getByText(/nothing to show "map\/field"/)).toHaveCount(0)
    // Another editor replaces the map. Show the conflict without losing the pending copy.
    const file = project.path('map/mapstudio/m10_00_00_00.msb.dcx')
    const before = readFileSync(file)
    const external = readFileSync(project.path('map/mapstudio/m60_44_50_00.msb.dcx'))
    writeFileSync(file, external)
    await page.keyboard.press('ControlOrMeta+s')
    const conflict = page.getByRole('dialog').filter({ hasText: 'changed outside Smithbox' })
    await expect(conflict).toContainText('m10_00_00_00.msb.dcx', { timeout: 15_000 })
    expect(readFileSync(file).equals(external)).toBe(true)
    await page.keyboard.press('Escape')
    await expect(conflict).toBeHidden()
    await expect(tree(/^\s*h000100_/)).toBeVisible()

    // Restoring the original input lets the same edit be saved without reopening the map.
    writeFileSync(file, before)
    await page.keyboard.press('ControlOrMeta+s')
    await expect(async () => {
      expect(readFileSync(file).equals(before)).toBe(false)
    }).toPass()

    await expect(tree(/^\s*m10_00_00_00 *Stormveil/)).toBeVisible()

    // A fresh process must see the duplicate in the saved file.
    await openCollisions()
    await expect(tree(/^\s*h000100_/)).toBeVisible()

    // Load a second map alongside the saved one.
    await maps.getByRole('textbox').fill('m60_44_50_00')
    await maps.getByRole('option', { name: /m60_44_50_00/ }).click({ button: 'right' })
    await project.picture(page, '6-map-menu')
    await menu(/^Load/).first().click()
    await expect(tree(/^\s*m60_44_50_00/)).toBeVisible({ timeout: 30_000 })
    await project.picture(page, '7-second')
    expect(problems).toEqual([])
  })
})
