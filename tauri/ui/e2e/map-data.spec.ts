import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

// The maps are made by crates/ed-map/tests/page.rs
test.describe('Map Data', () => {
  const project = editorProject({
    name: 'map-data',
    editor: 'map',
    files: '../../crates/ed-map/tests/fixtures/page_project',
    game: 8,
    enables: { EnableMapEditor: true },
  })

  test('the entries of a map are a table that can be edited', async ({ page }) => {
    test.setTimeout(120_000)
    const problems: string[] = []
    page.on('pageerror', (error) => problems.push(error.message))
    await page.setViewportSize({ width: 1720, height: 1300 })
    await project.open(page)
    const maps = project.panel(page, 'maps')
    const contents = project.panel(page, 'contents')
    const data = project.panel(page, 'data')
    const properties = project.panel(page, 'properties')
    const row = (name: string) => data.getByRole('option').filter({ hasText: name })
    const map = 'm10_00_00_00'

    await expect(data.getByText('No loaded map has been selected')).toBeVisible()
    await maps.getByRole('textbox').fill(map)
    await maps.getByRole('option', { name: new RegExp(map) }).click({ button: 'right' })
    await page.getByRole('menuitem', { name: /^Load Map( |$)/ }).click()
    await expect(data.getByText(`Current Map: ${map}`)).toBeVisible({ timeout: 30_000 })
    await expect(data.getByText('An overview of the map')).toBeVisible()
    await project.picture(page, '1-overview')

    await data.getByRole('button', { name: /^Part/ }).click()
    await data.getByRole('button', { name: /^Enemy/ }).click()
    await expect(row('c1000_9000')).toBeVisible()
    await row('c1000_9000').click()
    await expect(properties.locator('dl').getByRole('textbox', { name: 'Name', exact: true })).toHaveValue('c1000_9000')

    // One value for both
    await row('c0000_9000').click({ modifiers: ['Control'] })
    const cells = data.locator('[data-column="NPCParamID"]')
    await row('c1000_9000').click({ button: 'right' })
    await page.locator('.kit-popup').getByRole('menuitem', { name: 'Edit', exact: true }).click()
    await page.getByRole('menuitem', { name: 'NPCParamID' }).click()
    const input = data.getByRole('textbox', { name: 'NPCParamID' })
    await input.fill('77')
    await input.press('Enter')
    await expect(cells).toHaveText(['77', '77'])
    await project.picture(page, '2-table')
    await page.keyboard.press('Control+z')
    await expect(cells.first()).not.toHaveText('77')
    await expect(cells.last()).not.toHaveText('77')

    // And of one entry
    await cells.first().dblclick()
    await input.fill('78')
    await input.press('Tab')
    await expect(cells.first()).toHaveText('78')
    await expect(cells.last()).not.toHaveText('78')

    await data.getByRole('button', { name: 'Columns' }).click()
    await page.getByRole('textbox', { name: 'Search the fields' }).fill('Position')
    await page.getByRole('checkbox', { name: /^Position/ }).click()
    await expect(data.locator('[data-column="Position"]').first()).toHaveText('0, 0, 0')
    await project.picture(page, '3-columns')
    await page.keyboard.press('Escape')

    // The table goes where the selection goes
    await contents.getByRole('treeitem', { name: /^\s*Part/ }).dblclick()
    await contents.getByRole('treeitem', { name: /^\s*Collision/ }).dblclick()
    await contents.getByRole('treeitem', { name: /^\s*h000100/ }).click()
    await expect(row('h000100')).toHaveAttribute('aria-selected', 'true')
    expect(problems).toEqual([])
  })
})
