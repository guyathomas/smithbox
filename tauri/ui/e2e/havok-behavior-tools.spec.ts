import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

// The tools of the Behavior Editor on a small behavior
test.describe('Tools of the Behavior Editor', () => {
  const project = editorProject({
    name: 'havok-behavior-tools',
    editor: 'behavior',
    files: '../../crates/ed-havok/tests/fixtures/ui_project',
    game: 8,
    enables: { EnableHavokEditor: true, EnableBehaviorEditor: true },
  })

  test('they find, compare, bookmark and change objects', async ({ page }) => {
    test.setTimeout(300_000)
    const problems: string[] = []
    page.on('pageerror', (error) => problems.push(error.message))
    await page.setViewportSize({ width: 1720, height: 1000 })
    await project.open(page)
    const contents = project.panel(page, 'contents')
    const tools = page.locator('[data-panel^="behavior/tools"]')
    const tool = (name: string) => tools.getByRole('navigation').getByRole('button', { name, exact: true }).click()
    const undo = () => page.keyboard.press('Control+z')
    const list = (name: string) => tools.getByRole('listbox', { name, exact: true })

    // A search leads to its object
    await project.row(page, 'files', 'c9997').click()
    await expect(contents.getByRole('tree')).toBeVisible()
    await tool('Search')
    await tools.getByRole('combobox', { name: /^Search For/ }).click()
    await page.getByRole('option', { name: 'Animation', exact: true }).click()
    await tools.getByRole('textbox', { name: /^Animation, e.g/ }).fill('3003')
    await tools.getByRole('button', { name: 'Search', exact: true }).last().click()
    await expect(tools.getByText(/result\(s\)/)).toBeVisible()
    await list('Results')
      .getByRole('option', { name: /selector Attack3003_CMSG/ })
      .click()
    await expect(contents.getByRole('treeitem', { name: /^Attack3003_CMSG/, selected: true })).toBeVisible()
    await project.picture(page, '1-search')

    // It is bookmarked there
    await contents.getByRole('treeitem', { name: /^Attack3003_CMSG/ }).click({ button: 'right' })
    await page.getByRole('menuitem', { name: 'Bookmark', exact: true }).click()
    await tool('Bookmarks')
    await expect(tools.getByText('Bookmarks (1)')).toBeVisible()
    await contents.getByRole('treeitem').first().click()
    await tools.getByRole('button', { name: /Attack3003_CMSG/ }).click()
    await expect(contents.getByRole('treeitem', { name: /^Attack3003_CMSG/, selected: true })).toBeVisible()
    await project.picture(page, '2-bookmarks')

    // The file is checked by itself
    await tool('Problems')
    await expect(tools.getByText(/problems found/i)).toBeVisible()
    await project.picture(page, '3-problems')

    // Two fields of many objects are changed
    await tool('Mass Edit')
    await tools.getByRole('combobox', { name: /^Category/ }).click()
    await page.getByRole('option', { name: 'Animation Clips', exact: true }).click()
    await tools.getByRole('textbox', { name: 'Animation', exact: true }).fill('a000_0030*')
    await tools.getByRole('button', { name: 'Find', exact: true }).click()
    await expect(tools.getByText('8 match(es)')).toBeVisible()
    await project.picture(page, '4-find')
    await tools.getByRole('tab', { name: 'Edit' }).click()
    await tools.getByRole('combobox', { name: /^Pick a field/ }).click()
    await page.getByRole('option', { name: 'm_playbackSpeed', exact: true }).click()
    await tools.getByRole('textbox', { name: 'Value', exact: true }).fill('1.5')
    await page.keyboard.press('Enter')
    await expect(tools.getByText('8 change(s) to 8 object(s) in 1 file(s)')).toBeVisible()
    await expect(
      list('Changes')
        .getByRole('option', { name: /m_playbackSpeed: 1 -> 1.5/ })
        .first(),
    ).toBeVisible()
    await project.picture(page, '5-changes')
    await tools.getByRole('button', { name: 'Apply', exact: true }).click()
    await expect(tools.getByText('Changed 8 object(s) in 1 file(s).')).toBeVisible()

    // The comparison has them, and puts one back
    await tool('Changes')
    await expect(tools.getByText('8 added, 4 removed, 24 changed', { exact: true })).toBeVisible()
    await project.picture(page, '6-compared')
    await tools.getByRole('button', { name: 'Revert Values' }).first().click()
    await expect(tools.getByText('8 added, 4 removed, 23 changed', { exact: true })).toBeVisible()
    await undo()
    await undo()
    await expect(tools.getByText('8 added, 4 removed, 18 changed', { exact: true })).toBeVisible()

    // A variable drives them
    await tool('Variable Assignment')
    await tools.getByRole('textbox', { name: 'Animation', exact: true }).fill('a000_0030*')
    await tools.getByRole('button', { name: 'Find', exact: true }).click()
    await expect(tools.getByText('8 match(es)')).toBeVisible()
    await tools.getByRole('tab', { name: 'Assign' }).click()
    await tools.getByRole('textbox', { name: 'Variable', exact: true }).fill('SwingSpeed')
    await page.keyboard.press('Enter')
    await expect(tools.getByText('SwingSpeed (VARIABLE_TYPE_REAL) will be created.')).toBeVisible()
    await project.picture(page, '7-assign')
    await tools.getByRole('button', { name: 'Apply (8 links)' }).click()
    await expect(tools.getByText(/^\s*Linked 8 object/)).toBeVisible()
    await undo()

    // A template adds clips
    await tool('Templates')
    await expect(tools.getByText(/animations: /)).toBeVisible()
    await project.picture(page, '8-template')
    await page.keyboard.press('Escape')
    expect(problems).toEqual([])
  })
})
