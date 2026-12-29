import { expect, test } from '@playwright/test'
import { editorProject } from './editor-project'

// Generated time acts with a shared skeleton and a clip in a second binder.
// See crates/ed-tae/tests/viewport.rs.
const project = editorProject({
  name: 'script-tae-playback',
  editor: 'tae',
  game: 8,
  files: '../../crates/ed-tae/tests/fixtures/playback/ui_project',
  enables: { EnableTimeActEditor: true },
})
test.use({ actionTimeout: 120_000 })

test('the graph and simulation share the viewport clock', async ({ page }) => {
  test.setTimeout(600_000)
  const errors: string[] = []
  page.on('pageerror', (e) => errors.push(e.message))
  await page.setViewportSize({ width: 2640, height: 1080 })
  await project.open(page)
  const row = (list: string, text: string) => project.row(page, list, text)
  const scene = project.panel(page, 'viewport')
  const graph = project.panel(page, 'graph')
  await row('sources', 'c3000').click()
  await row('time-acts', 'a000').click()
  await row('animations', 'a000_003000').click()
  await expect(scene.locator('canvas')).toBeVisible({ timeout: 120_000 })
  await expect(scene.getByText(/c3000.*a000_003000/)).toBeVisible({ timeout: 120_000 })
  const quick = (name: string) => scene.getByRole('button', { name, exact: true })
  await expect(quick('Frame all')).toBeEnabled({ timeout: 120_000 })
  await quick('Frame all').click()
  await graph.getByRole('button', { name: /Step forward one frame/ }).click()
  await expect(graph.getByText('Frame: 1', { exact: true })).toBeVisible()
  await project.picture(page, 'clip')
  await graph.getByRole('button', { name: 'Play', exact: true }).click()
  await expect(graph.getByRole('button', { name: 'Pause', exact: true })).toBeVisible()
  await graph.getByRole('button', { name: 'Stop', exact: true }).click()
  await expect(graph.getByText('Frame: 0', { exact: true })).toBeVisible()
  await quick('Mesh').click()
  await expect(quick('Mesh')).toHaveAttribute('aria-pressed', 'false')
  await quick('Mesh').click()
  await expect(quick('Mesh')).toHaveAttribute('aria-pressed', 'true')
  await quick('Simulation').click()
  const tools = page.locator('[data-panel^="tae/tools"]')
  const toggle = tools.getByRole('checkbox', { name: 'Speed Events', exact: true })
  const before = await toggle.isChecked()
  await toggle.click()
  await expect(toggle).toBeChecked({ checked: !before })
  await project.picture(page, 'simulation')

  // A step added from the list and another from the tool use the same
  // clip. Each has to restart even though selecting it is a no-op.
  await row('animations', 'a000_003000').click({ button: 'right' })
  await page.getByRole('menuitem', { name: 'Add to Combo' }).click()
  await quick('Combo Builder').click()
  const action = (name: string) => tools.getByRole('button', { name, exact: true })
  const repeated = action('a000_003000')
  await expect(repeated).toHaveCount(1)
  await action('Add Selected Animation').click()
  await expect(repeated).toHaveCount(2)
  const loop = tools.getByRole('checkbox', { name: 'Loop Combo' })
  await loop.click()
  await expect(loop).toBeChecked()
  await action('Play Combo').click()
  await expect(tools.getByText(/Playing step [12] of 2/)).toBeVisible({ timeout: 120_000 })
  await action('Stop Combo').click()
  await expect(action('Stop Combo')).toHaveAttribute('aria-disabled', 'true')
  await project.picture(page, 'combo')
  await action('Bake Combo').click()
  const bake = page.getByRole('dialog', { name: 'Bake Combo' })
  await bake.getByRole('textbox').fill('3000')
  await expect(bake.getByRole('alert')).toBeVisible()
  await bake.getByRole('textbox').fill('4599')
  await expect(bake.getByText('Becomes a000_004599')).toBeVisible()
  await bake.getByRole('button', { name: 'Bake', exact: true }).click()
  await expect(row('animations', 'a000_004599')).toBeVisible({ timeout: 120_000 })
  await row('animations', 'a000_004599').click()
  await expect(scene.getByText(/c3000.*a000_004599/)).toBeVisible({ timeout: 120_000 })
  await project.picture(page, 'baked')
  await page.keyboard.press('Control+z')
  await expect(row('animations', 'a000_004599')).toHaveCount(0)
  await row('animations', 'a000_003005').click()
  await expect(scene.getByText(/c3000.*a000_003005/)).toBeVisible()
  await expect(graph.getByText('Frame: 0', { exact: true })).toBeVisible()
  expect(errors).toEqual([])
})
