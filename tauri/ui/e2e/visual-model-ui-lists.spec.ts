import { existsSync } from 'node:fs'
import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

// The path of a user from the project to a changed skeleton. The files are made by crates/ed-model/tests/ui_lists.rs
const project = editorProject({
  name: 'visual-model-ui-lists',
  editor: 'model',
  files: '../../crates/ed-model/tests/fixtures/ui_project',
  game: 7,
  enables: { EnableModelEditor: true },
})

test('from a project to a changed skeleton', async ({ page }) => {
  test.setTimeout(600_000)
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await page.setViewportSize({ width: 1720, height: 1000 })
  await project.open(page)
  const files = project.panel(page, 'files')
  const contents = project.panel(page, 'contents')
  const entry = (name: string | RegExp) => contents.getByRole('treeitem', { name })

  // Of two models the first is loaded
  await files.getByRole('textbox').fill('c10')
  await project.row(page, 'files', 'c1000').click()
  await expect(project.row(page, 'models', 'c1000_1')).toBeVisible()
  await project.row(page, 'models', 'c1000_1').click()
  await expect(entry('c1000_1')).toBeVisible()
  await expect(entry(/^Node \(7\)/)).toBeVisible()
  await project.picture(page, '1-contents')

  // The bones under each other, from the options of the list
  await contents.getByRole('button', { name: 'Contents: options' }).click()
  await page.getByRole('menuitem', { name: 'Contents List' }).hover()
  await page.getByRole('menuitemcheckbox', { name: 'Display Node Hierarchy' }).click()
  await entry(/^Node \(7\)/).click()
  for (const name of [/^Master(?! \[)/, /^Pelvis/, /^Spine(?! \[)/]) {
    await entry(name).click()
    await expect(entry(name)).toHaveAttribute('aria-selected', 'true')
    await page.keyboard.press('ArrowRight')
    await expect(entry(name)).toHaveAttribute('aria-expanded', 'true')
  }
  const tail = entry(/^Tail/)
  await tail.scrollIntoViewIfNeeded()
  await expect(tail).toHaveAttribute('aria-level', '5')

  // A bone goes under another one, and back
  await tail.dragTo(entry(/^Hand/))
  await expect(tail).toHaveAttribute('aria-level', '7')
  await expect(project.row(page, 'models', 'c1000_1')).toContainText('*')
  await expect(project.row(page, 'files', 'c1000')).toContainText('*')
  await project.picture(page, '2-reparented')
  await page.keyboard.press('Control+z')
  await expect(tail).toHaveAttribute('aria-level', '5')

  // The search finds dummies by their IDs
  await contents.getByRole('textbox').fill('ref:100')
  await expect(entry(/^Dummy \(2\/3\)/)).toBeVisible()
  await entry(/^Spine \[100\]/).click()
  await page.keyboard.press('Delete')
  await expect(entry(/^Dummy \(1\/2\)/)).toBeVisible()
  await project.picture(page, '3-search')

  // Another model, and back to the steps of this one
  await project.row(page, 'files', 'c1010').click()
  await expect(entry('c1010')).toBeVisible()
  await project.row(page, 'files', 'c1000').click()
  await expect(project.row(page, 'models', 'c1000_1')).toContainText('steps kept')
  await project.row(page, 'models', 'c1000_1').click()
  await expect(entry('c1000_1')).toBeVisible()
  await page.keyboard.press('Control+z')
  await expect(entry(/^Dummy \(2\/3\)/)).toBeVisible()
  await page.keyboard.press('Control+y')
  await page.keyboard.press('Control+s')
  await expect(project.row(page, 'files', 'c1000')).not.toContainText('*')
  expect(existsSync(project.path('chr/c1000.chrbnd.dcx'))).toBe(true)
  await project.picture(page, '4-saved')
  expect(problems).toEqual([])
})
