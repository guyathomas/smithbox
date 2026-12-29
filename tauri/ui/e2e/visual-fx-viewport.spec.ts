import { test, expect } from '@playwright/test'
import { editorProject } from './editor-project'

const project = editorProject({
  name: 'visual-fx-viewport',
  editor: 'fx',
  files: '../../crates/ed-fx/tests/fixtures/tree_project',
  game: 8,
  enables: { EnableFxEditor: true },
})
test.use({ actionTimeout: 120_000 })

test('seek the selected effect, replay it on a moving emitter and switch effects', async ({ page }) => {
  test.setTimeout(600_000)
  const errors: string[] = []
  page.on('pageerror', (e) => errors.push(e.message))
  await page.setViewportSize({ width: 2400, height: 1200 })
  await project.open(page)
  const scene = project.panel(page, 'viewport')
  const tools = page.locator('[data-panel^="fx/tools"]')
  const quick = (name: string) => scene.getByRole('button', { name, exact: true })
  const tree = project.panel(page, 'tree').getByRole('treeitem')
  await project.row(page, 'effects', 'f000000300').click()
  await expect(tree.filter({ hasText: 'Root (3): PointSprite' })).toBeVisible()
  await expect(quick('Frame Effect')).toBeEnabled({ timeout: 120_000 })
  await quick('Frame Effect').click()
  await quick('Preview').click()
  const time = tools.getByRole('slider', { name: 'Time', exact: true })
  await time.fill('0.25')
  await expect(quick('Play')).toBeVisible()
  await expect(scene.getByText(/0\.25 s · \d+ particles, \d+ nodes\./)).toBeVisible()
  await time.fill('0')
  await expect(scene.getByText(/^0\.00 s ·/)).toBeVisible()
  await quick('Play').click()
  await expect(quick('Pause')).toBeVisible()
  await quick('Pause').click()
  await expect(quick('Play')).toBeVisible()
  await project.picture(page, 'paused')

  await tools.getByRole('combobox', { name: /^Motion/ }).click()
  await page.locator('.kit-popup').getByRole('option', { name: 'Swing (weapon)' }).click()
  await expect(tools.getByRole('combobox', { name: /^Motion/ })).toContainText('Swing (weapon)')
  const shapes = tools.getByRole('checkbox', { name: 'Emitter Shapes', exact: true })
  const before = await shapes.isChecked()
  await shapes.click()
  await expect(shapes).toBeChecked({ checked: !before })
  await quick('Restart').click()
  await project.row(page, 'effects', 'f000000301').click()
  await time.fill('0.2')
  await expect(scene.getByText(/^0\.20 s ·/)).toBeVisible()
  await project.picture(page, 'motion')
  expect(errors).toEqual([])
})
