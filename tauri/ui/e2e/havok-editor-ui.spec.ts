import { mkdirSync, readdirSync, statSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

// Both editors of Havok files, from the lists to a save. The files are made by crates/ed-havok/tests/editor_ui.rs: a character
// with two Havok files and a text, and two binders with behaviors, of which the project has changed one
const files = '../../crates/ed-havok/tests/fixtures/ui_project'
const enables = { EnableHavokEditor: true, EnableBehaviorEditor: true }

test.describe('Havok Editor', () => {
  const project = editorProject({ name: 'havok-editor-ui', editor: 'hkx', files, game: 8, enables })

  test('files are found, copied, renamed, exported and saved', async ({ page }) => {
    test.setTimeout(600_000)
    const problems: string[] = []
    page.on('pageerror', (error) => problems.push(error.message))
    await page.setViewportSize({ width: 1720, height: 1000 })
    await project.open(page)
    const list = project.panel(page, 'files')
    const binders = project.panel(page, 'binders')
    const contents = project.panel(page, 'contents')
    const rows = list.getByRole('option')
    const item = (name: string | RegExp) => page.getByRole('menuitem', { name })

    await expect(binders.getByText('Choose a category to see its binders.')).toBeVisible()
    await project.panel(page, 'categories').getByText('Character', { exact: true }).click()
    await binders.getByRole('textbox').fill('c2010')
    await project.row(page, 'binders', 'c2010').click()
    await expect(rows).toHaveCount(2)
    await expect(list.getByText('1 other file(s) not shown')).toBeVisible()
    const file = rows.first()
    await file.click()
    await expect(file).toHaveAttribute('aria-selected', 'true')

    // The objects of the file
    const node = (name: RegExp) => contents.getByRole('treeitem', { name })
    await expect(contents.getByRole('treeitem')).toHaveCount(3)
    await node(/^First/).click()
    await expect(node(/^First/)).toHaveAttribute('aria-selected', 'true')
    await page.keyboard.press('ArrowRight')
    await expect(contents.getByRole('treeitem')).not.toHaveCount(3)
    await project.picture(page, '1-shown')
    await contents.getByRole('textbox').fill('second')
    await expect(node(/^First/)).toHaveCount(0)
    await contents.getByRole('textbox').fill('')

    // A copy in the same binder, with a name of its own
    await file.click()
    await page.keyboard.press('Control+c')
    await page.keyboard.press('Control+v')
    await expect(rows).toHaveCount(3)
    const copy = rows.filter({ hasText: 'c2010_1' })
    await copy.click({ button: 'right' })
    await item('Rename').hover()
    const name = page.getByRole('textbox', { name: 'New name' })
    await expect(name).toHaveValue('c2010_1')
    await project.picture(page, '2-menu')
    await name.fill('hero')
    await name.press('Enter')
    await expect(rows.filter({ hasText: 'hero' })).toHaveCount(1)
    await page.keyboard.press('Escape')
    await page.keyboard.press('Escape')

    // Files are written into a folder
    const folder = join(project.folder(), 'out')
    mkdirSync(folder)
    const data = { name: 'test/answer-dialogs', project: null, args: [{ kind: 'Paths', paths: [folder] }] }
    expect((await page.request.post(new URL('/api/call', page.url()).href, { data })).ok()).toBe(true)
    await rows.filter({ hasText: 'hero' }).click({ button: 'right' })
    await item('Export').click()
    await expect.poll(() => readdirSync(folder)).toEqual(['hero.hkx'])

    await rows.filter({ hasText: 'hero' }).click()
    await page.keyboard.press('Delete')
    await expect(rows).toHaveCount(2)
    await page.keyboard.press('Control+z')
    await expect(rows).toHaveCount(3)

    await page.keyboard.press('Control+s')
    await expect
      .poll(() => statSync(project.path('chr/c2010.chrbnd.dcx'), { throwIfNoEntry: false })?.size)
      .toBeTruthy()
    await expect(project.row(page, 'binders', '*')).toHaveCount(0)
    await project.picture(page, '3-saved')
    expect(problems).toEqual([])
  })
})

test.describe('Behavior Editor', () => {
  const project = editorProject({ name: 'havok-behaviors-ui', editor: 'behavior', files, game: 8, enables })

  test('the behaviors of all characters are in one list', async ({ page }) => {
    test.setTimeout(600_000)
    await page.setViewportSize({ width: 1720, height: 1000 })
    await project.open(page)
    const rows = project.panel(page, 'files').getByRole('option')
    const contents = project.panel(page, 'contents')
    await expect(rows).toHaveCount(2)
    await project.row(page, 'files', 'c9997').click()
    await project.panel(page, 'categories').getByText('All Objects', { exact: true }).click()
    await expect(contents.getByRole('treeitem', { name: /^hkRootLevelContainer/ })).toBeVisible()
    await project.picture(page, '1-shown')
    await project
      .panel(page, 'files')
      .getByRole('button', { name: /^Options/ })
      .click()
    await page.getByRole('menuitemcheckbox', { name: 'Show Character and Project Files' }).click()
    await expect(rows).toHaveCount(3)
    await page.keyboard.press('Escape')
    await project.row(page, 'files', 'Character Data').click()
    await expect(contents.getByRole('treeitem', { name: /^First/ })).toBeVisible()
  })
})
