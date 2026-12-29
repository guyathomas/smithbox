import { cpSync } from 'node:fs'
import { join } from 'node:path'
import { expect as baseExpect, test, type Page } from '@playwright/test'
import { editorProject } from './editor-project'

const expect = baseExpect.configure({ timeout: 45000 })

function ui(page: Page, project: ReturnType<typeof editorProject>) {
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
  const tab = (name: string) => tools.getByRole('tab', { name, exact: true })
  const errors: string[] = []
  page.on('pageerror', (error) => errors.push(error.message))
  async function load(map: string) {
    await page.setViewportSize({ width: 1840, height: 1240 })
    await project.open(page)
    await add(map)
    await expect(scene.locator('canvas')).toBeVisible({ timeout: 120000 })
  }
  async function add(map: string) {
    await maps.getByRole('textbox').fill(map)
    await maps.getByRole('option', { name: new RegExp(map) }).click({ button: 'right' })
    await page.getByRole('menuitem', { name: /^Load Map( |$)/ }).click()
    await expect(tree(new RegExp('^\\s*' + map))).toBeVisible()
  }
  return { tools, tree, tool, button, tab, load, add, errors, scene }
}

test.describe('Map visibility', () => {
  const project = editorProject({
    name: 'map-visibility',
    editor: 'map',
    game: 8,
    files: '../../crates/ed-map/tests/fixtures/page_project',
    enables: { EnableMapEditor: true },
  })
  test('measurements, overlays and quick view follow the selected map object', async ({ page }) => {
    test.setTimeout(360000)
    const { tools, tree, tool, button, scene, load, errors } = ui(page, project)
    await load('m10_00_00_00')
    await tree(/^\s*Part/).dblclick()
    await tree(/^\s*Enemy/).dblclick()
    await tree(/^\s*c1000_9000/).click()
    await tool('Ruler')
    await button('Use Selection').first().click()
    await expect(tools.getByRole('textbox', { name: 'Start X', exact: true })).toBeVisible()
    await button('Use Selection').last().click()
    await expect(tools.getByText('Distance: 0 m', { exact: true })).toBeVisible()
    const set = async (name: string, value: string) => {
      const input = tools.getByRole('textbox', { name, exact: true })
      await input.fill(value)
      await input.press('Enter')
      await expect(input).toHaveValue(value)
    }
    await set('Start X', '0')
    await set('End X', '4')
    await expect(tools.getByText('Distance: 4 m', { exact: true })).toBeVisible()
    await button('Move with Gizmo').last().click()
    await expect(button('Release Gizmo')).toBeEnabled()
    await button('Measure').click()
    await expect(tools.getByText('Click in the viewport to place the start point.')).toBeVisible()
    await button('Cancel Placing').click()
    await expect(button('Cancel Placing')).toBeDisabled()
    await project.picture(page, '2-ruler')
    await button('Clear').click()
    await expect(tools.getByText('Place both points to see the distance.')).toBeVisible()
    await tool('Viewport Filters')
    const image = scene.locator('img[src^="blob:"]')
    await expect(image).toBeVisible({ timeout: 120000 })
    const tooltip = tools.getByRole('checkbox', { name: 'Show selected properties at the cursor' })
    await tooltip.click()
    await expect(tooltip).toBeChecked()
    // Wait for the cursor overlay to mount in the viewport. The settings
    // checkbox reflects a local edit before the other panels receive it.
    await expect(scene.locator('[data-quick-view]')).toBeAttached()
    await scene.locator('canvas').hover()
    await expect(scene.getByRole('tooltip')).toContainText('c1000_9000')
    await project.picture(page, '3-quick')
    await tooltip.click()
    await expect(scene.getByRole('tooltip')).toHaveCount(0)
    const compass = tools.getByRole('checkbox', { name: 'Show compass' })
    await expect(image).toBeVisible()
    await compass.click()
    await expect(image).toHaveCount(0)
    await compass.click()
    await expect(image).toBeVisible()
    expect(errors).toEqual([])
  })

  test('selection, focus and undoing a change to game presence', async ({ page }) => {
    test.setTimeout(360000)
    const { tools, tree, tool, button, tab, load, errors } = ui(page, project)
    await load('m10_00_00_00')
    await tree(/^\s*Part/).dblclick()
    await tree(/^\s*Enemy/).dblclick()
    await tree(/^\s*c1000_9000/).click()
    await tool('Visibility')
    await button('Hide selection').click()
    await expect(tools.getByText(/^1 of \d+ objects hidden/)).toBeVisible()
    await button('Focus on selected maps').click()
    await expect(tools.getByText('m10_00_00_00', { exact: true })).toBeVisible()
    await project.picture(page, '1-focus')
    await button('Clear focus').click()
    await expect(button('Clear focus')).toBeDisabled()
    await tool('Property Actions')
    await tab('Game Visibility').click()
    await button('Make dummy').click()
    await expect(tree(/^\s*c1000_9000/)).toHaveCount(0)
    await page.keyboard.press('Control+z')
    await expect(tree(/^\s*Enemy/)).toBeVisible()
    await tool('Visibility')
    await expect(tools.getByText(/^1 of \d+ objects hidden/)).toBeVisible()
    await button('Show all objects').click()
    await expect(tools.getByText(/^0 of \d+ objects hidden/)).toBeVisible()
    expect(errors).toEqual([])
  })
})

test.describe('Nightreign session preview', () => {
  const project = editorProject({
    name: 'map-session',
    editor: 'map',
    game: 15,
    files: '../../crates/ed-map/tests/fixtures/param_links_project',
    enables: { EnableParamEditor: true, EnableMapEditor: true },
  })
  test('preview, random slot, loaded attach regions and small base reset', async ({ page }) => {
    test.setTimeout(360000)
    cpSync(
      join(import.meta.dirname, '../../crates/ed-map/tests/fixtures/placement_rules/session.msb.dcx'),
      project.path('map/mapstudio/m16_00_00_00.msb.dcx'),
    )
    const { tools, tool, tab, button, load, add, errors } = ui(page, project)
    await load('m60_11_09_02')
    await add('m16_00_00_00')
    await tool('Session Preview')
    await tools.getByRole('checkbox', { name: 'Preview Session' }).click()
    await expect(tools.getByText(/of \d+ assets and enemies/)).toBeVisible()
    await tools.getByRole('checkbox', { name: 'Use a Slot' }).click()
    await button('Roll').click()
    await tools.getByRole('combobox', { name: 'm16_00_00_00 Variation' }).click()
    await page.getByRole('option', { name: /^18 \(/ }).click()
    await expect(tools.getByRole('combobox', { name: 'm16_00_00_00 Variation' })).toContainText('18')
    await project.picture(page, '0-slot')
    await tab('Patterns').click()
    await tools.getByRole('combobox', { name: /^Map Pattern: / }).click()
    await page.getByRole('option', { name: '20 Night 1' }).click()
    await expect(tools.getByText(/1 of the pattern's 2 sites/)).toBeVisible()
    await project.picture(page, '1-pattern')
    await button('Show Bases in Place').click()
    await expect(tools.getByText('at attach in m60_11_09_02')).toBeVisible()
    await project.picture(page, '2-placed')
    await button('Reset').click()
    await expect(tools.getByText('at attach in m60_11_09_02')).toHaveCount(0)
    expect(errors).toEqual([])
  })
})

test.describe('Placed effects', () => {
  const project = editorProject({
    name: 'map-effects',
    editor: 'map',
    game: 8,
    files: '../../crates/ed-maptools/tests/fixtures/live_preview',
    enables: { EnableMapEditor: true, EnableFxEditor: true },
  })
  test('source filters, selection and playback follow the loaded map', async ({ page }) => {
    test.setTimeout(360000)
    const { tools, tool, button, load, errors } = ui(page, project)
    await load('m10_00_00_00')
    await tool('Viewport Filters')
    const toggle = (name: string) => tools.getByRole('checkbox', { name, exact: true })
    await toggle('Display effects').click()
    await expect(button('Pause')).toBeEnabled()
    const distance = tools.getByRole('textbox', { name: 'Max distance', exact: true })
    await distance.fill('1000')
    await distance.press('Enter')
    await expect(button('Torch')).toBeVisible({ timeout: 120000 })
    await expect(button('FX 1007')).toBeEnabled()
    await expect(button('Breeze')).toBeVisible()
    await expect(tools.getByText('1 missing from the FX bank')).toBeVisible({ timeout: 120000 })
    await button('Pause').click()
    await expect(button('Play')).toBeEnabled()
    await button('Torch').click()
    await toggle('Selected only').click()
    await expect(button('Breeze')).toHaveCount(0)
    await expect(button('Torch')).toBeVisible()
    await project.picture(page, '0-selected')
    await toggle('SFX').click()
    await expect(button('Torch')).toHaveCount(0)
    await toggle('SFX').click()
    await expect(button('Torch')).toBeVisible()
    await button('Stop').click()
    await expect(tools.getByText('Playback stopped.')).toBeVisible()
    await button('Restart').click()
    await expect(button('Pause')).toBeEnabled()
    await expect(button('Torch')).toBeVisible()
    await toggle('Display effects').click()
    await expect(button('Pause')).toHaveCount(0)
    expect(errors).toEqual([])
  })
})
