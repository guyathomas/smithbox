import { existsSync, readFileSync } from 'node:fs'
import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

// A file of the game's archive is found, looked into, exported and copied to the project
test.describe('File Browser', () => {
  const project = editorProject({
    name: 'core-file-browser',
    editor: 'file',
    files: '../../crates/ed-files/tests/fixtures/ui_project',
    game: 9,
    enables: { EnableFileBrowser: true },
  })

  test('browsing, exporting and searching', async ({ page }) => {
    test.setTimeout(120_000)
    const problems: string[] = []
    page.on('pageerror', (error) => problems.push(error.message))
    await page.setViewportSize({ width: 1720, height: 1300 })
    await project.open(page)
    const files = project.panel(page, 'files')
    const viewer = project.panel(page, 'item')
    const tools = page.locator('[data-panel^="file/tools"]')
    const search = files.getByRole('textbox')
    const row = (name: string) => files.getByRole('treeitem', { name, exact: true })

    await search.fill('path:/1000051991.wem')
    await row('1000051991.wem').click()
    await files.getByRole('button', { name: 'Copy to Project' }).click()
    await expect(viewer.getByText('Source: Project (replaces the game')).toBeVisible()
    await expect(viewer.getByText('Read from: project folder')).toBeVisible()
    expect(existsSync(project.path('1000051991.wem'))).toBe(true)
    await search.fill('path:/chr/c0000.chr')
    await row('c0000.chrbnd').click()
    await expect(viewer.getByText('Read from: game archive Data0.bdt')).toBeVisible()
    await expect(viewer.getByText('Format: BND4, DCX_DFLT_10000_24_9')).toBeVisible()
    const entries = viewer.getByRole('tree', { name: 'Internal Files' })
    await entries
      .getByRole('treeitem', { name: /readme/ })
      .first()
      .click()
    await expect(viewer.locator('.cm-line').first()).toHaveText('Hello')
    await entries.getByRole('treeitem', { name: /c0000\.tpf/ }).click()
    await viewer.getByRole('option', { name: 'c0000_n' }).click()
    await expect(viewer.getByRole('img', { name: /c0000_n/ })).toBeVisible()
    await project.picture(page, '1-texture')

    // Into the project's folder, as no other one is set
    await viewer.getByRole('button', { name: 'Export Container Unpacked' }).click()
    await expect(viewer.getByRole('status')).toContainText('6 exported')
    expect(readFileSync(project.path('chr/c0000-chrbnd-dcx/readme_1.txt'), 'utf8')).toBe('again')

    await files.getByRole('button', { name: 'Add Bookmark' }).click()
    await expect(files.getByRole('button', { name: 'Bookmarks (1)' })).toBeVisible()

    // The list opens the folders of the file that is shown
    await search.fill('')
    await expect(row('c0000.chrbnd')).toBeVisible()
    await row('chr').click()

    await tools.getByRole('navigation').getByRole('button', { name: 'Find in Binders' }).click()
    await tools.getByRole('textbox', { name: 'Name of the entry or texture' }).fill('000001')
    await tools.getByRole('button', { name: 'Search Selected Folder' }).click()
    await expect(tools.getByRole('status')).toContainText('1 matches in /chr')
    await tools.getByRole('button', { name: /a000_000001/ }).click()
    // It is in a binder of the binder, which opens for it
    await expect(entries.getByRole('treeitem', { name: /a000_000001/ })).toHaveAttribute('aria-selected', 'true')
    await project.picture(page, '2-found')

    await tools.getByRole('navigation').getByRole('button', { name: 'File Unpacker' }).click()
    await expect(tools.getByRole('checkbox', { name: /^\/chr/ })).toBeChecked()
    await project.picture(page, '3-unpacker')
    await tools.getByRole('navigation').getByRole('button', { name: 'File Exporter' }).click()
    await expect(tools.getByRole('button', { name: 'Export Container File' })).toBeVisible()
    await project.picture(page, '4-exporter')
    expect(problems).toEqual([])
  })
})
