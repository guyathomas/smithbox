import { copyFileSync, mkdirSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

const project = editorProject({
  name: 'map-navigation',
  editor: 'map',
  files: '../../crates/ed-map/tests/fixtures/page_project',
  game: 8,
  enables: { EnableMapEditor: true },
})

test('the map tool inspects both sets, draws the overlay and validates the synthetic navigation map', async ({
  page,
}) => {
  test.setTimeout(300_000)
  await page.setViewportSize({ width: 1820, height: 1320 })
  const errors: string[] = []
  page.on('pageerror', (e) => errors.push(e.message))
  const map = 'm10_01_00_00'
  const dir = join('map', 'm10', map)
  const fixture = join(import.meta.dirname, '../../crates/sb-navmesh/tests/fixtures/maps/er')
  mkdirSync(project.path(dir), { recursive: true })
  for (const ext of ['nva', 'nvmhktbnd']) {
    const file = join(dir, map + '.' + ext + '.dcx')
    copyFileSync(join(fixture, file), project.path(file))
  }
  copyFileSync(project.path('map/mapstudio/m10_00_00_00.msb.dcx'), project.path('map/mapstudio/' + map + '.msb.dcx'))
  await project.open(page)
  const maps = project.panel(page, 'maps')
  await maps.getByRole('textbox').fill(map)
  await maps.getByRole('option', { name: new RegExp(map) }).click({ button: 'right' })
  await page.getByRole('menuitem', { name: /^Load Map( |$)/ }).click()
  await expect(
    project
      .panel(page, 'contents')
      .getByRole('treeitem', { name: new RegExp(map) })
      .first(),
  ).toBeVisible({ timeout: 30000 })
  // Turn on the tool's actual overlay without first opening the Navigation panel.
  const scene = project.panel(page, 'viewport')
  await expect(scene.locator('canvas')).toBeVisible({ timeout: 120_000 })
  await scene.getByRole('button', { name: 'Settings', exact: true }).click()
  await page.getByRole('menuitem', { name: 'Object filters', exact: true }).hover()
  await expect(page.getByRole('menuitemcheckbox', { name: 'Navmesh models', exact: true })).toBeVisible()
  await page.getByRole('menuitemcheckbox', { name: 'Navmeshes', exact: true }).click()
  await page.keyboard.press('Escape')
  await page.keyboard.press('Escape')
  const tools = page.locator('[data-panel^="map/tools"]')
  const picker = tools.getByRole('combobox', { name: 'The tool to show' })
  if (await picker.count()) await picker.click()
  await page.getByText('Navigation', { exact: true }).last().click()
  const tab = (name: string) => tools.getByRole('tab', { name, exact: true })
  const button = (name: string) => tools.getByRole('button', { name, exact: true })
  await expect(tab('Overlay')).toBeVisible({ timeout: 45000 })
  const overlay = tools.getByRole('checkbox', { name: 'Show overlay', exact: true })
  await expect(overlay).toBeChecked({ timeout: 45_000 })
  await tab('Models').click()
  await button('001030').click()
  await expect(tools.getByText(/Model 1030:/)).toBeVisible({ timeout: 45_000 })
  await expect(button('n10_01_00_00_001030')).toBeVisible()
  await expect(button('o10_01_00_00_001030')).toBeVisible()
  await project.picture(page, '1-model')
  await button('Clear the selected model.').click()
  await expect(button('Clear the selected model.')).toHaveCount(0)
  for (const name of ['Edit', 'Gates', 'Face Data', 'Links', 'Stitch', 'Regenerate', 'Check']) {
    await tab(name).click()
    await expect(tab(name)).toHaveAttribute('aria-selected', 'true')
  }
  await button('Validate').click()
  await expect(tools.getByText(/^Check: /)).toBeVisible({ timeout: 45000 })
  await project.picture(page, '2-issues')
  await overlay.uncheck()
  await expect(overlay).not.toBeChecked()
  expect(errors).toEqual([])
})
