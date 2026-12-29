import { readFileSync } from 'node:fs'
import { expect, test } from '@playwright/test'
import { approveRetry, editorProject } from './editor-project'

// The path of a user through the Material Editor, from the project to the saved binder. The files are made by
// crates/ed-material/tests/ui.rs
const project = editorProject({
  name: 'visual-material-ui',
  editor: 'material',
  files: '../../crates/ed-material/tests/fixtures/ui_project',
  game: 8,
  enables: { EnableMaterialEditor: true },
})

test('from a project to the saved materials', async ({ page }) => {
  test.setTimeout(600_000)
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  await page.setViewportSize({ width: 1720, height: 1000 })
  await project.open(page)
  const files = project.panel(page, 'files')
  const parameters = project.panel(page, 'parameters')
  const textures = project.panel(page, 'textures')
  const tools = page.locator('[data-panel^="material/tools"]')

  await page.getByRole('tab', { name: 'MATBIN' }).click()
  await project.row(page, 'containers', 'allmaterial_dlc01').waitFor()
  await project.row(page, 'containers', 'allmaterial').first().click()
  await project.row(page, 'files', 'M[AMSN]_Rock').click()
  await expect(parameters.getByText('Changed from the game')).toBeVisible()
  await project.picture(page, '1-material')

  // A copy of it, for a model of one's own
  await files.getByRole('button', { name: 'Duplicate' }).click()
  const name = page.getByRole('dialog').getByRole('textbox')
  await expect(name).not.toHaveValue('')
  await name.fill('my_rock')
  await page.getByRole('dialog').getByRole('button', { name: 'Duplicate', exact: true }).click()
  await expect(project.row(page, 'files', 'my_rock')).toHaveAttribute('aria-selected', 'true')
  await expect(parameters.getByText('Not in the game: added by the project.')).toBeVisible()

  // Another shader. The key follows the path of a file, not this
  const shader = parameters.locator('[data-path="ShaderPath"]').getByRole('textbox')
  await shader.fill('N:\\mine\\M[AMSN]_Mine.shader')
  await shader.press('Tab')
  await expect(shader).toHaveValue('N:\\mine\\M[AMSN]_Mine.shader')

  // Its textures, once it is known where they are
  await textures.getByRole('button', { name: 'Scan Textures' }).first().click()
  await expect(textures.getByRole('button', { name: 'Scan Textures Again' })).toBeEnabled({ timeout: 60_000 })
  const pick = textures.getByRole('button', { name: 'Pick Texture...' }).first()
  await pick.click()
  const picker = page.getByRole('dialog')
  await picker.getByRole('textbox').fill('mine')
  await expect(picker.getByText('1 textures')).toBeVisible()
  await project.picture(page, '2-pick')
  await picker.getByRole('option', { name: 'mine' }).dblclick()
  await expect(picker).toBeHidden()
  await expect(textures.locator('[data-path="Samplers[0].Path"]').getByRole('textbox')).toHaveValue(/mine\.TIF$/)
  await project.picture(page, '3-textures')

  // What else is like it
  await tools.getByRole('button', { name: 'Search', exact: true }).first().click()
  await tools.getByRole('textbox', { name: 'Material Name' }).fill('rock')
  await tools.getByRole('button', { name: 'Search', exact: true }).last().click()
  await expect(tools.getByText('3 results in 3 materials.')).toBeVisible()
  await project.picture(page, '4-search')

  await tools.getByRole('button', { name: 'Shader Information' }).click()
  await expect(tools.getByText('Shader: M[AMSN]_Mine')).toBeVisible()
  await project.picture(page, '5-shader')
  await tools.getByRole('button', { name: 'Used By' }).click()
  await tools.getByRole('button', { name: 'Scan Models' }).click()
  await expect(tools.getByText('my_rock: 0 models.')).toBeVisible({ timeout: 60_000 })
  await tools.getByRole('button', { name: 'Problems' }).click()
  await tools.getByRole('radio', { name: 'All materials' }).click()
  await tools.getByRole('button', { name: 'Check', exact: true }).click()
  await expect(tools.getByText(/materials checked/)).toBeVisible()
  await project.picture(page, '6-problems')

  const saved = 'material/allmaterial.matbinbnd.dcx'
  const before = readFileSync(project.path(saved))
  await project.row(page, 'files', 'my_rock').click()
  await page.keyboard.press('Control+s')
  // One file of the binder is broken on purpose, and the check of the game's files holds it back
  await approveRetry(page, saved)
  expect(readFileSync(project.path(saved)).equals(before)).toBe(true)
  await expect(project.row(page, 'files', 'my_rock')).toContainText('*')
  await project.row(page, 'files', 'my_rock').click()
  await page.keyboard.press('Control+s')
  await expect.poll(() => readFileSync(project.path(saved)).equals(before)).toBe(false)
  await expect(project.row(page, 'files', 'my_rock')).not.toContainText('*')
  expect(problems).toEqual([])
})
