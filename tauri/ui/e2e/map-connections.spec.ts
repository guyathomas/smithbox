import { copyFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect as baseExpect, test } from '@playwright/test'
import { editorProject } from './editor-project'

const expect = baseExpect.configure({ timeout: 30_000 })

const project = editorProject({
  name: 'map-connections',
  editor: 'map',
  files: '../../crates/ed-map/tests/fixtures/page_project',
  game: 8,
  enables: { EnableMapEditor: true },
})

test('match a connection, create one from a collision and inspect its target map', async ({ page }) => {
  test.setTimeout(300_000)
  const errors: string[] = []
  page.on('pageerror', (error) => errors.push(error.message))
  const source = 'm60_40_40_00'
  const target = 'm60_41_38_00'
  for (const name of [source, target]) {
    copyFileSync(
      join(import.meta.dirname, '../../crates/ed-map/tests/fixtures/placement_rules/connects.msb.dcx'),
      project.path('map/mapstudio/' + name + '.msb.dcx'),
    )
  }
  await page.setViewportSize({ width: 1800, height: 1180 })
  await project.open(page)
  const maps = project.panel(page, 'maps')
  const contents = project.panel(page, 'contents')
  const properties = project.panel(page, 'properties')
  const tree = (name: RegExp) => contents.getByRole('treeitem', { name })
  const button = (name: string) => properties.getByRole('button', { name, exact: true })
  await maps.getByRole('textbox').fill(source)
  await maps.getByRole('option', { name: /m60_40_40_00/ }).click({ button: 'right' })
  await page.getByRole('menuitem', { name: /^Load Map( |$)/ }).click()
  await expect(tree(/^\s*m60_40_40_00/)).toBeVisible({ timeout: 30_000 })
  await tree(/^\s*Part/).dblclick()
  await tree(/^\s*Collision/).dblclick()
  await tree(/^\s*h000000_0000/).click()
  await expect(button('Match All Connects')).toBeVisible()
  await properties.getByRole('button', { name: /h000000_0001.*m60_30_38_00/ }).click()
  await expect(properties).toContainText('Shows 54 groups of m60_30_38_00')
  await expect(properties).toContainText('Open World Load Level 23')
  await button('Match Collision').click()
  await expect(button('Match Collision')).toHaveCount(0)
  await page.keyboard.press('ControlOrMeta+z')
  await expect(button('Match Collision')).toBeVisible()
  await button('Select h000000_0000').click()
  const field = properties.getByRole('textbox', { name: 'Create Connect to map:' })
  await field.fill(source)
  await expect(properties).toContainText("A connection can't link a map to itself.")
  await expect(button('Create Connect')).toBeDisabled()
  await field.fill(target)
  await expect(button('Create Connect')).toBeEnabled()
  await button('Create Connect').click()
  await expect(properties).toContainText('Target map: ' + target)
  await button('Load ' + target).click()
  await expect(button('View From Here')).toBeVisible({ timeout: 30_000 })
  await expect(properties).toContainText('Connections back from ' + target + ' (1)')
  await expect(button('h003000_0001')).toBeVisible()
  await button('View From Here').click()
  // The tool opens after the backend has resolved the collision and its loaded maps.
  const tools = page.locator('[data-panel^="map/tools"]')
  const display = tools.getByRole('tablist', { name: 'Display Groups' })
  await expect(display.getByRole('tab', { name: 'View', exact: true })).toHaveAttribute('aria-selected', 'true', {
    timeout: 45_000,
  })
  await expect(tools.getByRole('button', { name: 'Stop Collision View' })).toBeVisible()
  await expect(tools).toContainText('h000000_9000 shows the groups of h000000_0000')
  await project.picture(page, '1-target')
  expect(errors).toEqual([])
})
