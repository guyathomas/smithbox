import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

// Names are generated from the game's texts, time acts and behavior files, looked at and given. The files are made by
// crates/ed-tools/tests/row_names.rs
test.describe('Row Name Generator', () => {
  const project = editorProject({
    name: 'param-row-name-generator',
    editor: 'param',
    files: '../../crates/ed-tools/tests/fixtures/row_names_project',
    game: 8,
    enables: { EnableParamEditor: true, EnableTextEditor: true },
  })

  test('names for all params, by the page and the menu', async ({ page }) => {
    test.setTimeout(120_000)
    const problems: string[] = []
    page.on('pageerror', (error) => problems.push(error.message))
    await page.setViewportSize({ width: 1720, height: 1300 })
    await project.open(page)
    const tools = page.locator('[data-panel^="param/tools"]')
    await tools.getByRole('navigation').getByRole('button', { name: 'Row Names', exact: true }).click()
    await tools.getByRole('tab', { name: 'Generate' }).click()
    await tools.getByRole('button', { name: 'All Params', exact: true }).click()
    const status = tools.getByRole('status')
    await expect(status).toContainText('22 names')
    await project.picture(page, '1-preview')

    // A name leads to its row
    await tools.getByRole('button', { name: /BehaviorParam\s+202010300/ }).click()
    const rows = project.panel(page, 'rows')
    const behavior = rows.getByRole('option', { name: /202010300/ })
    await expect(behavior).toHaveAttribute('aria-selected', 'true')
    await expect(behavior).not.toContainText('Blaidd')
    await tools.getByRole('button', { name: 'Apply', exact: true }).click()
    await expect(behavior).toContainText('Blaidd - Attack3007')
    await expect(status).toHaveCount(0)
    await project.picture(page, '2-given')

    // One step for all of them, and the menu gives them at once
    await page.keyboard.press('Control+z')
    await expect(behavior).not.toContainText('Blaidd')
    await behavior.click({ button: 'right' })
    await page.getByRole('menuitem', { name: 'Name Manipulation' }).click()
    await page.getByRole('menuitem', { name: /^Generate/ }).click()
    await expect(behavior).toContainText('Blaidd - Attack3007')
    expect(problems).toEqual([])
  })
})
