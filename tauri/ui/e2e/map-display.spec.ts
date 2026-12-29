import { cpSync } from 'node:fs'
import { join } from 'node:path'
import { expect as baseExpect, test } from '@playwright/test'
import { editorProject } from './editor-project'

const expect = baseExpect.configure({ timeout: 30_000 })

const project = editorProject({
  name: 'map-display',
  editor: 'map',
  files: '../../crates/ed-map/tests/fixtures/page_project',
  game: 8,
  enables: { EnableMapEditor: true },
})

test('preview, store and edit shared groups and assign them from a collision', async ({ page }) => {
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
  await tool('Display Groups')
  const tab = (name: string) => tools.getByRole('tab', { name, exact: true })
  const cell = (name: string) => tools.getByRole('checkbox', { name, exact: true })
  const shown = cell('Shown 31')
  // The fixture leaves every draw group empty. C# and Smithbox hide unused groups by default.
  const unused = cell('Show unused groups')
  await expect(unused).toBeEnabled()
  await expect(unused).not.toBeChecked()
  await expect(shown).toHaveCount(0)
  await unused.click()
  await expect(unused).toBeChecked()
  await expect(shown).toBeChecked()
  await button('Hide All').click()
  await expect(shown).not.toBeChecked()
  await shown.click()
  await expect(shown).toBeChecked()
  await expect(cell('Shown 32')).not.toBeChecked()

  const preset = tools.getByRole('textbox', { name: 'Preset name' })
  await preset.fill('From the walkway')
  await preset.press('Enter')
  await button('Save Current View').click()
  await expect(button('Apply Last Used Preset')).toBeVisible()
  await button('Show All').click()
  await expect(cell('Shown 32')).toBeChecked()
  await button('Apply Last Used Preset').click()
  await expect(cell('Shown 32')).not.toBeChecked()
  await expect(shown).toBeChecked()

  await button('View From Collision').click()
  await expect(tools).toContainText(/Viewing from h000100/)
  await tab('Edit').click()
  const own = cell('Display 31')
  await expect(own).toBeEnabled()
  const previous = await own.isChecked()
  await own.click()
  await expect(own).toBeChecked({ checked: !previous })
  await page.keyboard.press('ControlOrMeta+z')
  await expect(own).toBeChecked({ checked: previous })
  const firstGroup = cell('Display 0')
  await expect(firstGroup).not.toBeChecked()
  await project.picture(page, '1-groups')

  await tab('Auto Assign').click()
  await button('Assign Groups').click()
  await expect(tools).toContainText(/Looked from 1 collisions/, { timeout: 60_000 })
  await project.picture(page, '2-automatic')
  await tab('Edit').click()
  // The first collision now belongs to group 0. Undo must remove that assignment.
  await expect(firstGroup).toBeChecked()
  await page.keyboard.press('ControlOrMeta+z')
  await expect(firstGroup).not.toBeChecked()
  await expect(own).toBeChecked({ checked: previous })
  expect(errors).toEqual([])
})
