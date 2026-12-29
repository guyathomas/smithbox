import { existsSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect as baseExpect, test } from '@playwright/test'
import { editorProject } from './editor-project'

const expect = baseExpect.configure({ timeout: 60_000 })
const project = editorProject({
  name: 'visual-character-scale',
  editor: 'model',
  files: '../../crates/ed-model/tests/fixtures/ui_project',
  game: 7,
  enables: { EnableModelEditor: true },
})

test('scaling a character refuses an existing ID and opens the new copy', async ({ page }) => {
  test.setTimeout(360_000)
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  const binder = (id: string) => `chr/${id}.chrbnd.dcx`
  const gameFile = (id: string) => readFileSync(join(project.folder(), 'game', binder(id)))
  const original = gameFile('c1000')
  const occupied = gameFile('c1010')
  await page.setViewportSize({ width: 1920, height: 1130 })
  await project.open(page)
  const contents = project.panel(page, 'contents')
  await project.row(page, 'files', 'c1000').click()
  await project.row(page, 'models', 'c1000_1').click()
  const current = contents.getByRole('treeitem', { name: 'c1000_1' })
  await expect(current).toBeVisible()
  const scale = page.getByRole('menuitem', { name: 'Scale Character...' })
  // The tree can appear before the character query finishes. Each context menu
  // takes a snapshot of the available actions when it opens.
  await expect
    .poll(async () => {
      await current.click({ button: 'right' })
      const reload = page.getByRole('menuitem', { name: 'Reload from Disk' })
      await expect(reload).toBeVisible()
      if (await scale.isVisible()) return true
      await page.keyboard.press('Escape')
      await expect(reload).toBeHidden()
      return false
    })
    .toBe(true)
  await scale.click()

  const dialog = page.getByRole('dialog', { name: 'Scale Character' })
  const id = dialog.getByRole('textbox', { name: 'New character ID' })
  const apply = dialog.getByRole('button', { name: 'Scale', exact: true })
  await expect(dialog.getByText(/Copy c1000 as c1001/)).toBeVisible()
  await id.fill('c1010')
  await id.press('Enter')
  await expect(dialog.getByText(/c1010 is already a character/)).toBeVisible()
  await expect(apply).toBeDisabled()
  expect(existsSync(project.path(binder('c1010')))).toBe(false)

  await dialog.getByRole('button', { name: 'Suggest' }).click()
  await expect(dialog.getByText(/Copy c1000 as c1001/)).toBeVisible()
  await project.picture(page, 'plan')
  await apply.click()
  await expect(dialog.getByText(/c1000 was copied as c1001/)).toBeVisible()
  await expect(dialog.getByText(/Models: 2 /)).toBeVisible()
  await project.picture(page, 'copy')
  await dialog.getByRole('button', { name: 'Open c1001' }).click()
  await expect(dialog).toBeHidden()
  await expect(contents.getByRole('treeitem', { name: /^c1001/ })).toBeVisible()
  await expect(project.row(page, 'models', 'c1001_1')).toBeVisible()
  expect(readFileSync(project.path(binder('c1001')))).not.toEqual(original)
  expect(existsSync(project.path(binder('c1000')))).toBe(false)
  expect(gameFile('c1000')).toEqual(original)
  expect(gameFile('c1010')).toEqual(occupied)
  expect(problems).toEqual([])
})
