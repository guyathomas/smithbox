import { readFileSync } from 'node:fs'
import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

// A face from its row to a save, with the characters that wear it and the tools. The files are made by
// crates/ed-facegen/tests/facegen_core/editor.rs
const project = editorProject({
  name: 'visual-facegen-ui',
  editor: 'facegen',
  files: '../../crates/ed-facegen/tests/fixtures/ui_project',
  game: 8,
  enables: { EnableFaceGenEditor: true, EnableParamEditor: true },
})

test('a face is found, edited, given to a character and saved', async ({ page }) => {
  test.setTimeout(600_000)
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await page.setViewportSize({ width: 1720, height: 1000 })
  await project.open(page)
  const faces = project.panel(page, 'faces')
  const fields = project.panel(page, 'properties')
  const references = project.panel(page, 'references')
  const tools = page.locator('[data-panel^="facegen/tools"]')
  const dialog = page.getByRole('dialog')
  const row = (text: string) => project.row(page, 'faces', text)
  const undo = () => page.keyboard.press('Control+z')

  await expect(faces.getByText('15 of 15 faces')).toBeVisible()
  await faces.getByRole('textbox').fill('face')
  await expect(faces.getByText('6 of 15 faces')).toBeVisible()
  await row('Face 1').click()
  await expect(row('Face 1')).toHaveAttribute('aria-selected', 'true')
  await expect(references.getByText('Worn by 4')).toBeVisible()
  await project.picture(page, 'facegen-1-shown')

  // A character's param row links back to its face, whose ID differs from the character ID.
  await references
    .getByRole('button', { name: /^CharaInitParam:/ })
    .first()
    .click()
  const characters = page.locator('[data-panel="param/rows@0"]').getByRole('listbox', { name: 'Rows' })
  await characters.getByRole('option', { selected: true }).click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'Jump', exact: true }).click()
  await page.getByRole('menuitem', { name: 'Open in FaceGen Editor', exact: true }).click()
  await expect(row('Face 1')).toHaveAttribute('aria-selected', 'true')
  await expect(references.getByText('Worn by 4')).toBeVisible()

  // A slider, by its value in the game and by its grip. Undo is that of the Param Editor
  const age = fields.locator('[data-path="faceGeoData00"]')
  const text = age.getByRole('textbox')
  const old = await text.inputValue()
  await text.fill('-999')
  await text.press('Enter')
  await expect(age.getByRole('slider')).toHaveValue('255')
  await age.getByRole('slider').focus()
  await page.keyboard.press('ArrowLeft')
  await expect(age.getByRole('slider')).toHaveValue('254')
  await row('Face 1').click()
  await undo()
  await expect(age.getByRole('slider')).toHaveValue('255')
  await undo()
  await expect(text).toHaveValue(old)

  // The search counts for the fields
  const search = fields.getByRole('search').getByRole('textbox')
  await search.fill('skin_color')
  await expect(fields.locator('[data-path="faceGeoData00"]')).toHaveCount(0)
  await search.fill('')
  await expect(text).toBeVisible()

  // Another character wears it
  await faces.getByRole('button', { name: 'Assign to Characters...' }).click()
  await dialog.getByRole('checkbox', { name: /Npc 1$/ }).click()
  await project.picture(page, 'facegen-2-assign')
  await dialog.getByRole('button', { name: 'Apply to 1 Rows' }).click()
  await expect(references.getByText('Worn by 5')).toBeVisible()

  // Variations
  await tools.getByRole('button', { name: 'Randomise' }).first().click()
  await tools.getByRole('button', { name: 'Make 5 Variations' }).click()
  await expect(faces.getByText(/of 20 faces/)).toBeVisible()
  await project.picture(page, 'facegen-3-randomise')
  await row('Face 1').first().click()
  await undo()
  await expect(faces.getByText(/of 15 faces/)).toBeVisible()

  await tools.getByRole('button', { name: 'Problems' }).first().click()
  await tools.getByRole('button', { name: 'Check Faces' }).click()
  await expect(tools.getByText(/faces aren't worn by any character/)).toBeVisible()
  await project.picture(page, 'facegen-4-check')

  // A face goes into a file of the project and comes back as a new one
  await row('Face 2').click()
  await tools.getByRole('button', { name: 'Face Library' }).first().click()
  await tools.getByRole('radiogroup', { name: 'Save the Shown Face' }).getByRole('radio').nth(1).click()
  await tools.getByRole('button', { name: 'Save to Library' }).click()
  await expect(tools.getByText(/saved the face to/)).toBeVisible()
  await tools.getByRole('radiogroup', { name: 'Library', exact: true }).getByRole('radio').nth(1).click()
  await tools.getByRole('button', { name: /^Face 2/ }).click()
  await project.picture(page, 'facegen-5-library')
  await tools.getByRole('button', { name: 'Import as New Face' }).click()
  await expect(faces.getByText(/of 16 faces/)).toBeVisible()

  const file = project.path('regulation.bin')
  const before = readFileSync(file)
  await page.keyboard.press('Control+s')
  // The params are made up, and the check says so
  await dialog.getByRole('button', { name: 'Save Anyway' }).click()
  await expect.poll(() => readFileSync(file).equals(before), { timeout: 30_000 }).toBe(false)
  expect(problems).toEqual([])
})
