import { cpSync } from 'node:fs'
import { join } from 'node:path'
import { expect as baseExpect, test } from '@playwright/test'
import { editorProject } from './editor-project'

const project = editorProject({
  name: 'map-collision',
  editor: 'map',
  files: '../../crates/ed-map/tests/fixtures/page_project',
  game: 8,
  enables: { EnableMapEditor: true },
})

test('inspect and create collision, place a cutter and check unused collision', async ({ page }) => {
  test.setTimeout(480_000)
  const expect = baseExpect.configure({ timeout: 30_000 })
  const errors: string[] = []
  page.on('pageerror', (error) => errors.push(error.message))
  cpSync(
    join(import.meta.dirname, '../../crates/ed-maptools/tests/fixtures/collision'),
    project.path('map/m10/m10_00_00_00'),
    { recursive: true },
  )
  await page.setViewportSize({ width: 1820, height: 1320 })
  await project.open(page)
  const maps = project.panel(page, 'maps')
  const tree = (name: RegExp) => project.panel(page, 'contents').getByRole('treeitem', { name })
  const tools = page.locator('[data-panel^="map/tools"]')
  const button = (name: string) => tools.getByRole('button', { name, exact: true })
  const tab = (name: string) => tools.getByRole('tab', { name, exact: true })
  const check = (name: string) => tools.getByRole('checkbox', { name, exact: true })
  await maps.getByRole('textbox').fill('m10_00')
  await maps.getByRole('option', { name: /m10_00_00_00/ }).click({ button: 'right' })
  await page.getByRole('menuitem', { name: /^Load Map( |$)/ }).click()
  await expect(tree(/^\s*m10_00_00_00/)).toBeVisible({ timeout: 30_000 })
  await expect(project.panel(page, 'viewport').locator('canvas')).toBeVisible({ timeout: 120_000 })
  await tree(/^\s*Part/).dblclick()
  await tree(/^\s*Collision/).dblclick()
  await tree(/^\s*h000100/).click()
  const picker = tools.getByRole('combobox', { name: 'The tool to show' })
  if (await picker.count()) {
    await picker.click()
    await page.getByRole('option', { name: 'Collision', exact: true }).click()
  } else {
    await button('Collision').click()
  }
  await expect(tab('Edit')).toBeVisible({ timeout: 45_000 })
  await project.picture(page, '0-edit')
  await tools.getByRole('combobox', { name: /^Layer:/ }).click()
  await page.getByRole('option', { name: 'High', exact: true }).click()
  await button('Display High Collision').click()
  await expect(button('Display High Collision')).toHaveCount(0)
  await button('Start Collision Edit').click()
  await expect(button('Stop Collision Edit')).toBeVisible()
  await expect(check('Link High and Low')).toBeChecked()
  await button('Stop Collision Edit').click()
  await tab('Material').click()
  await expect(check('Show Material Overlay')).toBeChecked()
  await expect(tools).toContainText(/\d+ faces\)/, { timeout: 30000 })
  await project.picture(page, '1-material')
  await tab('Subtract').click()
  await button('Place at Selection').click()
  await expect(check('Move with Gizmo')).toBeChecked()
  const size = tools.getByRole('textbox', { name: 'Size X', exact: true })
  await size.fill('1.5')
  await size.press('Enter')
  await expect(size).toHaveValue('1.5')
  await expect(tools).toContainText(/triangles removed|doesn't reach/)
  await project.picture(page, '2-subtract')
  await button('Clear Box').click()
  await expect(check('Move with Gizmo')).toHaveCount(0)
  await tab('Merge').click()
  await expect(button('Merge')).toBeDisabled()
  await tab('Cleanup').click()
  await expect(tools).toContainText('High collision: h10_00_00_00_000100.hkx.dcx')
  await button('Delete High Collision').click()
  await page.getByRole('button', { name: 'Cancel', exact: true }).click()
  await button('Find Unused').click()
  await expect(tools).toContainText('Every collision file of m10_00_00_00 is used by a part.')
  await tab('Create').click()
  const number = tools.getByRole('textbox', { name: 'Model ID', exact: true })
  await expect(number).toHaveValue(/^\d{6}$/)
  await expect(tools).toContainText('Triangles: 2')
  await tools.getByRole('combobox', { name: /^Shape:/ }).click()
  await page.getByRole('option', { name: 'Triangle', exact: true }).click()
  await expect(tools).toContainText('Triangles: 1')
  await expect(tools.getByRole('img', { name: 'Preview' })).toBeVisible()
  await number.fill('000100')
  await number.press('Enter')
  await button('Overwrite Collision').click()
  await expect(page.getByRole('button', { name: 'Overwrite', exact: true })).toBeVisible()
  await page.getByRole('button', { name: 'Cancel', exact: true }).click()
  await number.fill('008753')
  await number.press('Enter')
  await expect(button('Create Collision')).toBeEnabled()
  await expect(tools.getByRole('img', { name: 'Preview' })).toBeVisible()
  await project.picture(page, '3-create')
  await button('Create Collision').click()
  await expect(button('Select h008753')).toBeVisible()
  await button('Select h008753').click()
  await expect(tree(/^\s*h008753/)).toBeVisible()
  await expect(tools.getByRole('alert')).toHaveCount(0)
  expect(errors).toEqual([])
})
