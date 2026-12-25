import { existsSync, mkdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

// Dummies and materials from one model to another and through a file, an OBJ file, the dummies with an ID, and the map parts that
// have the model. The files are made by crates/ed-model/tests/ui_lists.rs and transfer_export.rs
const project = editorProject({
  name: 'visual-model-transfer-export',
  editor: 'model',
  files: '../../crates/ed-model/tests/fixtures/ui_project',
  game: 7,
  enables: { EnableModelEditor: true },
})

test('data of models goes to other places', async ({ page }) => {
  test.setTimeout(600_000)
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await page.setViewportSize({ width: 1720, height: 1000 })
  await project.open(page)
  const contents = project.panel(page, 'contents')
  const tools = page.locator('[data-panel^="model/tools"]')
  const button = (name: string | RegExp) => tools.getByRole('button', { name, exact: true })
  const textbox = (name: string) => tools.getByRole('textbox', { name, exact: true })
  const box = (name: string | RegExp) => tools.getByRole('checkbox', { name })
  const heading = (name: string) => contents.getByRole('treeitem', { name: new RegExp(`^${name} \\(`) })
  const answer = async (path: string) => {
    const args = [{ kind: 'Paths', paths: [path] }]
    const data = { name: 'test/answer-dialogs', project: null, args }
    expect((await page.request.post(new URL('/api/call', page.url()).href, { data })).ok()).toBe(true)
  }

  await project.row(page, 'files', 'c1000').first().click()
  await expect(heading('Dummy')).toContainText('Dummy (3)')

  // From another model
  await button('Data Transfer').click()
  await textbox('Source Model').fill('c1010')
  await button('c1010').click()
  await box('[101] Master / -').check()
  await box(/^Skin/).check()
  await textbox('ID offset').fill('500')
  await page.keyboard.press('Tab')
  await expect(button('Copy 1 dummies and 1 materials into c1000')).toBeEnabled()
  await project.picture(page, '1-from-model')
  await button('Copy 1 dummies and 1 materials into c1000').click()
  await expect(tools.getByText(/^Added 1 dummies, added 1 and replaced 0 materials/)).toBeVisible()
  await expect(heading('Dummy')).toContainText('Dummy (4)')
  await expect(heading('Material')).toContainText('Material (3)')

  // Out to a file and in again
  const json = join(project.folder(), 'c1000.json')
  await tools.getByRole('tab', { name: 'Export' }).click()
  await box('Selected objects only').uncheck()
  await box('Materials').uncheck()
  await expect(tools.getByText('4 dummies and 0 materials.')).toBeVisible()
  await answer(json)
  await button('Export to File').click()
  await expect(tools.getByText(/^Exported 4 dummies and 0 materials to /)).toBeVisible()
  await project.picture(page, '2-export')
  expect(JSON.parse(readFileSync(json, 'utf8'))).toMatchObject({ Game: 'SDT', SourceModel: 'c1000' })
  await tools.getByRole('tab', { name: 'Import' }).click()
  await answer(json)
  await button('Open File').click()
  await expect(tools.getByText('c1000.json: from c1000 (SDT), 4 dummies and 0 materials.')).toBeVisible()
  await project.picture(page, '3-import')
  await button('Import 4 dummies and 0 materials into c1000').click()
  await expect(heading('Dummy')).toContainText('Dummy (8)')

  // As an OBJ file
  const folder = join(project.folder(), 'models')
  mkdirSync(folder)
  await tools.getByRole('tab', { name: 'OBJ' }).click()
  await button('Select Current FLVER').click()
  await box(/^Mesh: 0/).uncheck()
  await textbox('Output Directory').fill(folder)
  await page.keyboard.press('Tab')
  await button('Generate OBJ').click()
  await expect(tools.getByText(/^Exported OBJ file: /)).toBeVisible()
  await project.picture(page, '4-obj')
  const obj = readFileSync(join(folder, 'c1000.obj'), 'utf8')
  expect(obj).toContain('g mesh_1')
  expect(obj).not.toContain('g mesh_0')
  expect(existsSync(join(folder, 'c1000.mtl'))).toBe(true)

  // The dummies with an ID, from the menu of one of them to the tool
  await heading('Dummy').click()
  await page.keyboard.press('ArrowRight')
  // The import has added a second one, and selected all that it added
  const same = contents.getByRole('treeitem', { name: /\[601\]/ })
  const selected = contents.getByRole('treeitem', { selected: true })
  await same.first().click()
  await expect(selected).toHaveCount(1)
  await same.first().click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'Select All With Ref ID 601' }).click()
  await expect(selected).toHaveCount(2)
  await same.last().click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'Change Reference IDs...' }).click()
  await expect(tools.getByText('2 of 2 dummies change: 601 → 701')).toBeVisible()
  await project.picture(page, '5-dummies')
  await button('Apply (2)').click()
  await expect(contents.getByRole('treeitem', { name: /\[701\]/ })).toHaveCount(2)

  // The parts of the maps. The other maps of the game aren't in the test's folder
  await button('Used By').click()
  await button('Use Loaded Model').click()
  const map = tools.getByRole('treeitem', { name: /^m10_00_00_00/ })
  await expect(map).toBeVisible({ timeout: 60_000 })
  await map.click()
  await page.keyboard.press('ArrowRight')
  await expect(button('c1000_0001')).toBeVisible()
  await project.picture(page, '6-used-by')
  expect(problems).toEqual([])
})
