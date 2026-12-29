import { copyFileSync, existsSync, mkdirSync } from 'node:fs'
import { join } from 'node:path'
import { expect as baseExpect, test } from '@playwright/test'
import { editorProject } from './editor-project'

const project = editorProject({
  name: 'map-light-shell',
  editor: 'map',
  files: '../../crates/ed-map/tests/fixtures/page_project',
  game: 5,
  enables: { EnableMapEditor: true, EnableTextureEditor: true },
})

test('build and select a shadow-only map piece from two opposite corners', async ({ page }) => {
  test.setTimeout(480_000)
  const expect = baseExpect.configure({ timeout: 45_000 })
  const errors: string[] = []
  page.on('pageerror', (error) => errors.push(error.message))
  const map = 'm10_00_00_00'
  const fixtures = join(import.meta.dirname, '../../crates')
  copyFileSync(join(fixtures, 'sb-msb/tests/fixtures/ds3/empty.msb'), project.path('map/mapstudio/' + map + '.msb.dcx'))
  mkdirSync(project.path('map/m30_00_00_00'), { recursive: true })
  copyFileSync(
    join(fixtures, 'ed-maptools/tests/fixtures/light-shell/ds3.before'),
    project.path('map/m30_00_00_00/m30_00_00_00_999992.mapbnd.dcx'),
  )
  await page.setViewportSize({ width: 1820, height: 1320 })
  await project.open(page)
  const maps = project.panel(page, 'maps')
  await maps.getByRole('textbox').fill(map)
  await maps.getByRole('option', { name: /m10_00_00_00/ }).click({ button: 'right' })
  await page.getByRole('menuitem', { name: /^Load Map( |$)/ }).click()
  const tree = (name: RegExp) => project.panel(page, 'contents').getByRole('treeitem', { name })
  await expect(tree(/^\s*m10_00_00_00/)).toBeVisible()
  await expect(project.panel(page, 'viewport').locator('canvas')).toBeVisible({ timeout: 120_000 })
  const tools = page.locator('[data-panel^="map/tools"]')
  const button = (name: string) => tools.getByRole('button', { name, exact: true })
  async function tool(name: string) {
    const picker = tools.getByRole('combobox', { name: 'The tool to show' })
    if (await picker.count()) {
      await picker.click()
      await page.getByRole('option', { name, exact: true }).click()
    } else {
      await button(name).click()
    }
  }
  await tool('Light Shell')
  await expect(tools).toContainText("Built on the game's own light shell")
  const help = button('How this works: show the list')
  const steps = tools.getByText(/1\. Click Place Points/)
  await expect(steps).toHaveCount(0)
  await help.click()
  await expect(steps).toBeVisible()
  await help.click()
  await expect(steps).toHaveCount(0)
  await expect(tools).toContainText('m10_00_00_00_900000')
  await expect(button('Create Light Shell')).toBeDisabled()
  await tools.getByRole('combobox', { name: /^Placement:/ }).click()
  await page.getByRole('option', { name: 'Gizmo', exact: true }).click()
  await button('Add Point').click()
  await expect(tools).toContainText('Points: 1')
  await button('Add Point').click()
  await expect(tools).toContainText('Points: 2')
  const z = tools.getByRole('textbox', { name: '2 Z', exact: true })
  await z.fill('8')
  await z.press('Enter')
  await expect(button('Create Light Shell')).toBeEnabled()
  await project.picture(page, '0-outline')
  await button('Create Light Shell').click()
  await expect(tools).toContainText(/Saved .*900000\.mapbnd/, { timeout: 120_000 })
  const select = tools.getByRole('button', { name: /^Select m900000/ })
  await expect(select).toBeVisible()
  await select.click()
  await expect(tree(/^\s*m900000/)).toBeVisible()
  expect(existsSync(project.path('map/m10_00_00_00/m10_00_00_00_900000.mapbnd.dcx'))).toBe(true)
  await project.picture(page, '1-created')
  await tool('Break Data')
  await expect(tools).toContainText('Destructible Objects')
  await expect(button('Generate for All Maps')).toBeEnabled()
  await button('Generate for Loaded Maps').click()
  await expect(tools).toContainText('Checked 1')
  await expect(tools.getByRole('alert')).toHaveCount(0)
  expect(errors).toEqual([])
})
