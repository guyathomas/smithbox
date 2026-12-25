import { readFileSync } from 'node:fs'
import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

// The scripts that go with a behavior: from an event to the line that names it, and what is typed there
test.describe('Scripts of a behavior', () => {
  const project = editorProject({
    name: 'havok-behavior-scripts',
    editor: 'behavior',
    files: '../../crates/ed-havok/tests/fixtures/ui_project',
    game: 8,
    enables: { EnableHavokEditor: true, EnableBehaviorEditor: true },
  })

  test('an event leads to its script, which is changed, checked and saved', async ({ page }) => {
    test.setTimeout(300_000)
    const problems: string[] = []
    page.on('pageerror', (error) => problems.push(error.message))
    await page.setViewportSize({ width: 1720, height: 1000 })
    await project.open(page)
    const contents = project.panel(page, 'contents')
    const properties = project.panel(page, 'properties')
    const script = project.panel(page, 'script')
    const choose = (name: string) => project.panel(page, 'categories').getByText(name, { exact: true }).click()

    await project.row(page, 'files', 'c9997').click()
    await choose('Events')
    await expect(contents.getByText(/The scripts name 1 event/)).toBeVisible()
    await contents.getByRole('combobox', { name: /^Filter/ }).click()
    await page.getByRole('option', { name: 'Named by script', exact: true }).click()
    await expect(contents.getByRole('option')).toHaveCount(2)
    await contents.getByRole('option', { name: /W_Move/ }).click()
    await expect(properties.getByText('Named in scripts: 2 line(s)')).toBeVisible()
    await project.picture(page, '1-events')

    // To the line, and to another script and back
    await properties.getByRole('button', { name: 'c2010.hks:16' }).click()
    const caret = script.locator('.cm-lineNumbers .code-caret-line')
    const line = script.locator('.cm-line').nth(15)
    await expect(caret).toHaveText('16')
    await expect(script.getByRole('combobox', { name: /^Script/ })).toContainText('c2010.hks')
    await script.getByRole('combobox', { name: /^Function/ }).click()
    await page.getByRole('option', { name: 'Update' }).click()
    await expect(caret).toHaveText('7')
    await script.getByRole('button', { name: 'Back', exact: true }).click()
    await expect(caret).toHaveText('16')

    // What is typed takes effect when the editor is left
    await script.getByRole('button', { name: 'Edit', exact: true }).click()
    await line.click()
    await page.keyboard.press('Home')
    await page.keyboard.type('oops oops ')
    await script.getByRole('button', { name: 'Check', exact: true }).click()
    await expect(script.getByText(/^\s*Check failed: 1 error/)).toBeVisible()
    await expect(script.getByText('Unsaved', { exact: true })).toBeVisible()
    await project.picture(page, '2-check')
    await script.getByRole('button', { name: 'Revert', exact: true }).click()
    await expect(line).not.toContainText('oops')
    await script.getByRole('button', { name: 'Check', exact: true }).click()
    await expect(script.getByText(/^\s*Check passed/)).toBeVisible()

    // Now the event is only named once
    await script.getByRole('textbox', { name: 'Script', exact: true }).focus()
    await line.click()
    await page.keyboard.press('Home')
    await page.keyboard.type('-- ')
    await page.keyboard.press('Control+s')
    await expect(script.getByText('Project copy')).toBeVisible()
    await expect(script.getByText('Unsaved', { exact: true })).toHaveCount(0)
    const saved = readFileSync(project.path('action/script/c2010.hks'), 'utf8')
    expect(saved).toContain('    -- ExecEvent("W_Move")\n')
    await project.picture(page, '3-saved')
    expect(problems).toEqual([])
  })
})
