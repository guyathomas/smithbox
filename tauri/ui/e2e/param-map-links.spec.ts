import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

// What rows of Nightreign put in the maps. The files are made by crates/ed-map/tests/param_links.rs
test.describe('Links from params to maps', () => {
  const project = editorProject({
    name: 'param-map-links',
    editor: 'param',
    files: '../../crates/ed-map/tests/fixtures/param_links_project',
    game: 15,
    enables: { EnableParamEditor: true, EnableMapEditor: true, EnableModelEditor: true },
  })

  test('slots, a site and a pattern', async ({ page }) => {
    test.setTimeout(120_000)
    const problems: string[] = []
    page.on('pageerror', (error) => problems.push(error.message))
    await page.setViewportSize({ width: 1720, height: 1300 })
    await project.open(page)
    const params = project.panel(page, 'params')
    const rows = project.panel(page, 'rows')
    const fields = project.panel(page, 'fields')

    // The slots of a row, and an edit that is taken back
    await params.getByRole('option', { name: /RandomAppearParam/ }).click()
    await project.panel(page, 'tables').getByRole('option', { name: /100/ }).click()
    await rows.getByRole('option', { name: /Late/ }).click()
    await expect(fields.getByText(/^\s*70 of 100/)).toBeVisible()
    await fields.getByRole('checkbox', { name: /^Slot 0:?( |$)/ }).click()
    await expect(fields.getByText(/^\s*71 of 100/)).toBeVisible()
    await page.keyboard.press('Control+z')
    await expect(fields.getByText(/^\s*70 of 100/)).toBeVisible()
    await project.picture(page, '1-slots')

    // A site, with its base and its attach point
    await params.getByRole('option', { name: /LotResultSmallBaseAndSpot/ }).click()
    await rows.getByRole('option', { name: /^\s*5( |$)/ }).click()
    await expect(fields.getByText('Attach point: 1 Lake')).toBeVisible()
    await expect(fields.getByText(/m32_10_00_00 \(Fort\), variation 2/)).toBeVisible()
    await project.picture(page, '2-site')

    // A pattern leads to its rows and is copied
    const tools = page.locator('[data-panel^="param/tools"]')
    await tools.getByRole('navigation').getByRole('button', { name: 'Map Pattern', exact: true }).click()
    await tools.getByRole('combobox', { name: /^Pattern/ }).click()
    await page
      .locator('.kit-popup')
      .getByRole('option', { name: /Night 1/ })
      .click()
    await expect(tools.getByText(/^\s*1 play area rows, 2 flag rows, 2 sites/)).toBeVisible()
    await project.picture(page, '3-pattern')
    await tools.getByRole('button', { name: 'Clone Pattern', exact: true }).click()
    await expect(tools.getByRole('combobox', { name: /^Pattern/ })).toContainText('22')
    await tools.getByRole('button', { name: /^\s*2: playArea1 4/ }).click()
    await expect(rows.getByRole('option', { name: /^\s*2( |$)/ })).toHaveAttribute('aria-selected', 'true')
    expect(problems).toEqual([])
  })
})
