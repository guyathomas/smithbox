import { existsSync } from 'node:fs'
import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

// The path of a user from a changed model to what is saved. The files are made by crates/ed-model/tests/ui_lists.rs
const project = editorProject({
  name: 'visual-model-check-diff',
  editor: 'model',
  files: '../../crates/ed-model/tests/fixtures/ui_project',
  game: 7,
  enables: { EnableModelEditor: true },
})

test('from changes to a save that is stopped', async ({ page }) => {
  test.setTimeout(600_000)
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await page.setViewportSize({ width: 1720, height: 1000 })
  await project.open(page)
  const contents = project.panel(page, 'contents')
  const properties = project.panel(page, 'properties')
  const tools = page.locator('[data-panel^="model/tools"]')
  const entry = (name: RegExp) => contents.getByRole('treeitem', { name })
  const button = (name: string) => tools.getByRole('button', { name, exact: true })
  await project.row(page, 'files', 'c1010').click()

  // A bone with another name is another one, and a mesh gets a material that there isn't
  await entry(/^Node \(7\)/).click()
  await entry(/^Tail/).click()
  const name = properties.locator('[data-path="Name"]').getByRole('textbox')
  await expect(name).toHaveValue('Tail')
  await name.fill('Fin')
  await name.press('Enter')
  await expect(entry(/^Fin/).locator('[data-vanilla=Added]')).toHaveCount(1)
  await entry(/^Mesh \(2\)/).click()
  await entry(/^Cloth \[Body\]/).click()
  const material = properties.locator('[data-path="MaterialIndex"]').getByRole('textbox')
  await material.fill('9')
  await material.press('Enter')

  await tools.getByRole('button', { name: 'Vanilla Comparison' }).click()
  await expect(tools.getByRole('tab', { name: 'Added (1)' })).toBeVisible()
  await tools.getByRole('tab', { name: 'Added (1)' }).click()
  await button('Bone: Fin').click()
  await expect(tools.getByText("Bone: Fin isn't in vanilla.")).toBeVisible()
  await project.picture(page, '1-compared')
  await tools.getByRole('tab', { name: 'Modified (1)' }).click()
  await tools.getByRole('button', { name: /^Mesh: / }).click()
  await expect(tools.getByText('MaterialIndex', { exact: true })).toBeVisible()

  // The save has to wait
  await page.keyboard.press('Control+s')
  const dialog = page.getByRole('dialog', { name: 'Model Save Check' })
  await expect(dialog.getByRole('status')).toContainText('1 errors')
  await project.picture(page, '2-stopped')
  const file = project.path('chr/c1010.chrbnd.dcx')
  expect(existsSync(file)).toBe(false)
  await dialog.getByRole('button', { name: 'Mesh 1' }).click()
  await expect(entry(/^Entry 1 \[Body\]/).and(contents.locator('[aria-selected=true]'))).toHaveCount(1)

  // Leave the floating check open for Check Again, but move it clear of Edit History.
  const box = (await dialog.boundingBox())!
  const panel = (await tools.boundingBox())!
  const left = panel.x < box.x ? box.x * 2 : 0
  await page.mouse.move(box.x + 160, box.y + 12)
  await page.mouse.down()
  await page.mouse.move(left + 160, box.y + 12, { steps: 4 })
  await page.mouse.up()
  await expect.poll(async () => (await dialog.boundingBox())!.x).toBeCloseTo(left)

  // Back to before the mesh was changed
  await tools.getByRole('button', { name: 'Edit History' }).click()
  await expect(tools.getByRole('heading', { name: 'Steps (2 of 2)' })).toBeVisible()
  await tools.getByRole('button', { name: /^2\. / }).click()
  await expect(material).not.toHaveValue('9')
  await dialog.getByRole('button', { name: 'Check Again' }).click()
  await expect(dialog.getByText('Nothing here stops the save.')).toBeVisible()
  await dialog.getByRole('button', { name: 'Save', exact: true }).click()
  await expect(dialog).toHaveCount(0)
  await expect(() => expect(existsSync(file)).toBe(true)).toPass()

  // The model keeps its history while another one is shown
  await project.row(page, 'files', 'c1000').click()
  const kept = tools.getByRole('group', { name: 'c1010' })
  await expect(kept).toContainText('2 steps')
  await project.picture(page, '3-history')
  await kept.getByRole('button', { name: 'Load' }).click()
  await expect(tools.getByRole('heading', { name: 'Steps (1 of 2)' })).toBeVisible()
  expect(problems).toEqual([])
})
