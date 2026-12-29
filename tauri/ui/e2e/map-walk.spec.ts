import { cpSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

const project = editorProject({
  name: 'map-walk',
  editor: 'map',
  files: '../../crates/ed-map/tests/fixtures/page_project',
  game: 8,
  enables: { EnableMapEditor: true },
})

test('walk on a loaded collision, pause and return to editing forbidden boxes', async ({ page }) => {
  test.setTimeout(300_000)
  const errors: string[] = []
  page.on('pageerror', (error) => errors.push(error.message))
  cpSync(
    join(import.meta.dirname, '../../crates/ed-maptools/tests/fixtures/walk'),
    project.path('map/m10/m10_00_00_00'),
    { recursive: true },
  )
  await page.setViewportSize({ width: 1800, height: 1180 })
  await project.open(page)
  const maps = project.panel(page, 'maps')
  const tree = (name: RegExp) => project.panel(page, 'contents').getByRole('treeitem', { name })
  const tools = page.locator('[data-panel^="map/tools"]')
  const scene = project.panel(page, 'viewport')
  const tool = async (name: string) => {
    const picker = tools.getByRole('combobox', { name: 'The tool to show' })
    if (await picker.count()) await picker.click()
    await page.getByText(name, { exact: true }).last().click()
  }
  const button = (name: string) => tools.getByRole('button', { name, exact: true })

  await maps.getByRole('textbox').fill('m10_00')
  await maps.getByRole('option', { name: /m10_00_00_00/ }).click({ button: 'right' })
  await page.getByRole('menuitem', { name: /^Load Map( |$)/ }).click()
  await expect(tree(/^\s*m10_00_00_00/)).toBeVisible({ timeout: 30_000 })
  await expect(scene.locator('canvas')).toBeVisible({ timeout: 120_000 })
  await tree(/^\s*Part/).dblclick()
  await tree(/^\s*Collision/).dblclick()
  await tree(/^\s*h000100/).click()
  await tool('First Person')
  await button('Spawn Below Selection').click()
  await expect(tools).toContainText('The spawn is on walkable ground', { timeout: 30_000 })
  await button('Enter First Person').click()
  await expect(scene).toContainText(/First person: .* to release the mouse/, { timeout: 30_000 })
  const position = tools.locator('code').first()
  const at = await position.innerText()
  await page.keyboard.down('w')
  try {
    await expect(position).not.toHaveText(at, { timeout: 20_000 })
  } finally {
    await page.keyboard.up('w')
  }
  await project.picture(page, '1-walk')
  await page.keyboard.press('Escape')
  await expect(scene).toContainText('First person paused', { timeout: 15_000 })
  await button('Exit First Person').click()
  await expect(scene).not.toContainText('First person paused')
  await expect(button('Enter First Person')).toBeEnabled({ timeout: 15_000 })

  await tool('Forbidden Regions')
  await button('Create File').click()
  await expect(tools).toContainText('0 boxes:')
  await button('Add in Front of Camera').click()
  await expect(tools).toContainText('1 boxes:')
  // The Tools navigation also has a Duplicate button. Act on the selected box.
  const fields = tools.locator('section', { has: page.getByRole('textbox', { name: 'Size X', exact: true }) })
  const size = fields.getByRole('textbox', { name: 'Size X', exact: true })
  const boxAction = (name: string) => fields.getByRole('button', { name, exact: true })
  await expect(size).toHaveValue('4')
  await size.fill('8')
  await size.press('Enter')
  await expect(size).toHaveValue('8')
  await boxAction('Duplicate').click()
  await expect(tools).toContainText('2 boxes:')
  await expect(fields.getByRole('heading', { name: 'Box 1', exact: true })).toBeVisible()
  await expect(size).toHaveValue('8')
  await boxAction('Frame').click()
  await project.picture(page, '2-boxes')
  await boxAction('Delete').click()
  await expect(tools).toContainText('1 boxes:')
  await page.keyboard.press('ControlOrMeta+z')
  await expect(tools).toContainText('2 boxes:')
  expect(errors).toEqual([])
})
