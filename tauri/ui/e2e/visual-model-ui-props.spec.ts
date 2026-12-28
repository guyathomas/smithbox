import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

// The path of a user from the project to changed fields. The files are made by crates/ed-model/tests/ui_lists.rs
const project = editorProject({
  name: 'visual-model-ui-props',
  editor: 'model',
  files: '../../crates/ed-model/tests/fixtures/ui_project',
  game: 7,
  enables: { EnableModelEditor: true },
})

test('from a project to changed fields', async ({ page }) => {
  test.setTimeout(600_000)
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await page.setViewportSize({ width: 1720, height: 1000 })
  await project.open(page)
  const contents = project.panel(page, 'contents')
  const properties = project.panel(page, 'properties')
  const entry = (name: RegExp) => contents.getByRole('treeitem', { name })
  const row = (path: string) => properties.locator(`[data-path="${path}"]`)
  await expect(properties.getByText('Nothing is selected.')).toBeVisible()
  await project.row(page, 'files', 'c1010').click()

  // The parent of a bone, by its name
  await entry(/^Node \(7\)/).click()
  await entry(/^Tail/).click()
  await expect(row('Name').getByRole('textbox')).toHaveValue('Tail')
  await project.picture(page, '1-bone')
  await row('ParentIndex').getByRole('combobox').click()
  await page.getByRole('option', { name: '3: Hand' }).click()
  await expect(row('ParentIndex').getByRole('combobox')).toContainText('3: Hand')
  // To the new parent, whose links followed
  await row('ParentIndex').getByText('Select the referenced object.').click()
  await expect(row('Name').getByRole('textbox')).toHaveValue('Hand')
  await expect(row('FirstChildIndex')).toContainText(/\b5\b/)
  await project.picture(page, '2-parent')

  // Two dummies at once
  await entry(/^Dummy \(3\)/).click()
  const dummies = contents.getByRole('treeitem', { name: /\[10\d\]/ })
  await dummies.first().click()
  await dummies.nth(1).click({ modifiers: ['ControlOrMeta'] })
  await expect(properties.getByText('Editing multiple objects.')).toBeVisible()
  const id = row('ReferenceID').getByRole('textbox')
  await id.fill('220')
  await id.press('Enter')
  await expect(contents.getByRole('treeitem', { name: /\[220\]/ })).toHaveCount(2)
  await page.keyboard.press('Escape')
  await project.picture(page, '3-dummies')

  // A search for a value, and an entry more
  await entry(/^Material \(2\)/).click()
  await entry(/^Cloth/).click()
  await properties.getByRole('textbox', { name: /search/ }).fill('val:cloth_a')
  await expect(row('Textures[0].Path')).toBeVisible()
  await expect(row('Name')).toHaveCount(0)
  await properties.getByRole('textbox', { name: /search/ }).fill('')
  await row('Textures').getByRole('button', { name: 'Add a new entry to the end of this list.' }).click()
  await expect(row('Textures[1]')).toHaveCount(1)
  await project.picture(page, '4-material')
  expect(problems).toEqual([])
})
